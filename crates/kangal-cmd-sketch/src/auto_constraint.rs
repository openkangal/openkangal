// SPDX-License-Identifier: AGPL-3.0-or-later
//! Constraints the Sketcher adds by itself while drawing and editing
//! (docs/design/auto-constraints.md): coincidences with what a click snapped
//! to, tangency of a line drawn touching a circle, the joints Quick Trim
//! leaves, the parallelism a distance between two lines implies.
//!
//! Every one goes through [`add`], which asks the solver first: a constraint
//! the user did not ask for never makes a sketch over-constrained or
//! inconsistent. It is left out instead.

use crate::constrain::{self, on_current_branch};
use crate::geom2;
use crate::sketch::{ConstraintId, ConstraintKind, Geom, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_solve::Status;
use std::mem::discriminant;

/// Is `r` a curve (a line, circle, arc, spline or axis), not a point?
pub fn is_curve(sketch: &Sketch, r: &Ref) -> bool {
    match r.geom {
        Geom::HAxis | Geom::VAxis => true,
        Geom::Origin => false,
        Geom::Element(id) => {
            r.part == Part::Curve
                && sketch
                    .element(id)
                    .is_some_and(|e| !matches!(e.curve, SketchEntity::Point { .. }))
        }
    }
}

/// The circle or arc a curve reference stands for.
pub fn circle_curve(sketch: &Sketch, r: &Ref) -> Option<SketchEntity> {
    if r.part != Part::Curve {
        return None;
    }
    let e = sketch.element(r.element()?)?;
    matches!(
        e.curve,
        SketchEntity::Circle { .. } | SketchEntity::Arc { .. }
    )
    .then(|| e.curve.clone())
}

/// Does the constraint say anything the solver can use? A coincidence of two
/// curves, of a reference with itself, of a point with the curve it belongs
/// to says nothing.
fn meaningful(sketch: &Sketch, kind: &ConstraintKind) -> bool {
    let ConstraintKind::Coincident { a, b } = kind else {
        return true;
    };
    if a == b {
        return false;
    }
    let (ca, cb) = (is_curve(sketch, a), is_curve(sketch, b));
    if ca && cb {
        return false;
    }
    if ca || cb {
        let (point, curve) = if ca { (b, a) } else { (a, b) };
        if point.element().is_some() && point.element() == curve.element() {
            return false;
        }
    }
    true
}

/// Is there a constraint of the same kind on the same references already?
fn duplicate(sketch: &Sketch, kind: &ConstraintKind) -> bool {
    let key = |k: &ConstraintKind| {
        let mut refs = k.refs();
        refs.sort_by_key(|r| format!("{r:?}"));
        refs
    };
    let want = key(kind);
    sketch
        .constraints
        .iter()
        .any(|c| discriminant(&c.kind) == discriminant(kind) && key(&c.kind) == want)
}

/// Adds `kind`, on the branch the geometry is on, unless it says nothing, is
/// there already, or the solver finds it redundant with the constraints the
/// sketch has or in conflict with them. Returns its id when it was added.
pub fn add(sketch: &mut Sketch, kind: ConstraintKind) -> Option<ConstraintId> {
    let kind = on_current_branch(sketch, kind);
    if !meaningful(sketch, &kind) || duplicate(sketch, &kind) {
        return None;
    }
    let mut trial = sketch.clone();
    let id = trial.constrain(kind.clone());
    let solved = constrain::solve(&mut trial, &[]);
    if solved.redundant.contains(&id) || solved.conflicting.contains(&id) {
        return None;
    }
    // The solver may blame another constraint of the dependent set (the
    // point-on-axis coincidences of both ends when a Vertical joins them):
    // what counts is whether the sketch has more it blames than before.
    let before = blame(sketch);
    let after = (
        solved.redundant.len() + solved.conflicting.len(),
        solved.status == Status::Inconsistent,
    );
    if after.0 > before.0 || (after.1 && !before.1) {
        return None;
    }
    Some(sketch.constrain(kind))
}

/// `kind` on the branch the geometry is on, unless it says nothing or is
/// there already: an automatic constraint to add now and check later with
/// [`prune`], when the user's own constraints of the same step are in.
pub fn admit(sketch: &Sketch, kind: ConstraintKind) -> Option<ConstraintKind> {
    let kind = on_current_branch(sketch, kind);
    (meaningful(sketch, &kind) && !duplicate(sketch, &kind)).then_some(kind)
}

/// How many constraints the solver blames, and whether it found no solution.
fn blame(sketch: &Sketch) -> (usize, bool) {
    let mut trial = sketch.clone();
    let solved = constrain::solve(&mut trial, &[]);
    (
        solved.redundant.len() + solved.conflicting.len(),
        solved.status == Status::Inconsistent,
    )
}

/// Does constraint `id` of the sketch make it redundant, conflicting or
/// inconsistent where it is not without it?
pub fn adds_blame(sketch: &Sketch, id: ConstraintId) -> bool {
    let mut without = sketch.clone();
    without.unconstrain(id);
    let (base, now) = (blame(&without), blame(sketch));
    now.0 > base.0 || (now.1 && !base.1)
}

/// Takes out of the sketch the automatic constraints `auto` (added in this
/// step, in order) that make it redundant, conflicting or inconsistent where
/// it was not without them: the latest first, so SmartPick yields before a
/// snap, and every one yields to the constraints the user asked for. Keeps
/// the order and ids of the others. Returns the ids taken out.
pub fn prune(sketch: &mut Sketch, auto: &[ConstraintId]) -> Vec<ConstraintId> {
    let mut without = sketch.clone();
    for id in auto {
        without.unconstrain(*id);
    }
    let base = blame(&without);
    let worse = |b: (usize, bool)| b.0 > base.0 || (b.1 && !base.1);
    let mut now = blame(sketch);
    let mut out = Vec::new();
    for id in auto.iter().rev() {
        if !worse(now) {
            break;
        }
        let mut trial = sketch.clone();
        trial.unconstrain(*id);
        let then = blame(&trial);
        if then.0 < now.0 || (now.1 && !then.1) {
            *sketch = trial;
            now = then;
            out.push(*id);
        }
    }
    out
}

/// What a symmetry of the points `a` and `b` may imply: the direction of a
/// line between them, and a point as far from one as from the other.
fn beside_symmetry(sketch: &Sketch, new: ConstraintId, a: Ref, b: Ref) -> Vec<ConstraintId> {
    let both = |p: Ref, q: Ref| (p, q) == (a, b) || (p, q) == (b, a);
    let joins = |r: &Ref| {
        let id = r.element().filter(|_| r.part == Part::Curve);
        id.is_some_and(|id| both(Ref::start(id), Ref::end(id)))
    };
    let implied = |kind: &ConstraintKind| match kind {
        ConstraintKind::Horizontal { line } | ConstraintKind::Vertical { line } => joins(line),
        ConstraintKind::Perpendicular { a, b, .. } => joins(a) || joins(b),
        ConstraintKind::Equidistant { a, b, .. } => both(*a, *b),
        _ => false,
    };
    (sketch.constraints.iter())
        .filter(|c| c.id != new && implied(&c.kind))
        .map(|c| c.id)
        .collect()
}

/// The weaker constraints a new constraint of the user's may imply: the
/// point-on-curve coincidences of the points it places (a midpoint, a
/// coincidence of two points, a concentricity, a fix).
fn weaker(sketch: &Sketch, new: ConstraintId, kind: &ConstraintKind) -> Vec<ConstraintId> {
    if let ConstraintKind::Symmetric { a, b, .. } = kind {
        return beside_symmetry(sketch, new, *a, *b);
    }
    let point = |r: &Ref| !is_curve(sketch, r);
    // A circle's centre, for a concentricity.
    let centre = |r: &Ref| match r.element() {
        Some(id) if circle_curve(sketch, r).is_some() => Ref::center(id),
        _ => *r,
    };
    let points: Vec<Ref> = match kind {
        ConstraintKind::Midpoint { point, .. } => vec![*point],
        ConstraintKind::Coincident { a, b } if point(a) && point(b) => vec![*a, *b],
        ConstraintKind::Concentric { a, b } => vec![centre(a), centre(b)],
        // A fixed point, or the points of a fixed element.
        ConstraintKind::Fix { geom, .. } if point(geom) => vec![*geom],
        ConstraintKind::Fix { geom, .. } => match geom.element() {
            Some(id) => vec![Ref::start(id), Ref::end(id), Ref::center(id)],
            None => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    sketch
        .constraints
        .iter()
        .filter(|c| c.id != new)
        .filter(|c| match &c.kind {
            ConstraintKind::Coincident { a, b } => {
                point(a) != point(b) && (points.contains(a) || points.contains(b))
            }
            _ => false,
        })
        .map(|c| c.id)
        .collect()
}

/// The stronger constraint replaces the weaker one it implies: when the user's
/// new constraint `new` makes the sketch redundant only because it implies a
/// constraint already there (a Midpoint on a point that lies on the line, a
/// Coincidence of a point that lies on a curve the other point is on, a
/// Concentricity of circles whose centres lie on the H axis, a Fix of a point
/// on an axis), that constraint is taken out, the latest first. A constraint
/// the new one does not imply is never touched, and the new one stays in any
/// case. Returns the ids taken out.
pub fn replace_implied(sketch: &mut Sketch, new: ConstraintId) -> Vec<ConstraintId> {
    let Some(kind) = sketch.constraint(new).map(|c| c.kind.clone()) else {
        return Vec::new();
    };
    let candidates = weaker(sketch, new, &kind);
    if candidates.is_empty() {
        return Vec::new();
    }
    let mut without = sketch.clone();
    without.unconstrain(new);
    let base = blame(&without);
    let worse = |b: (usize, bool)| b.0 > base.0 || (b.1 && !base.1);
    let mut now = blame(sketch);
    let mut out = Vec::new();
    for id in candidates.into_iter().rev() {
        if !worse(now) {
            break;
        }
        let mut trial = sketch.clone();
        trial.unconstrain(id);
        let then = blame(&trial);
        if then.0 < now.0 || (now.1 && !then.1) {
            *sketch = trial;
            now = then;
            out.push(id);
        }
    }
    out
}

/// A line from `a` to `b` whose ends lie on what they snapped to
/// (`a_on`, `b_on`). Where an end lies on a circle or an arc and the line
/// nearly touches it there (its point of contact within `reach` of the
/// end), the line is made exactly tangent, as SmartPick does. Returns
/// the ends, moved along their circles where needed, and for each end the
/// circle or arc the line touches there.
pub fn tangent_line(
    sketch: &Sketch,
    (a, a_on): (DVec2, Option<Ref>),
    (b, b_on): (DVec2, Option<Ref>),
    reach: f64,
) -> (DVec2, DVec2, Option<Ref>, Option<Ref>) {
    let circle = |r: Option<Ref>| {
        let r = r?;
        let curve = circle_curve(sketch, &r)?;
        let (c, radius) = geom2::circle_of(&curve)?;
        Some((r, curve, c, radius))
    };
    let (ca, cb) = (circle(a_on), circle(b_on));
    // Both ends on circles: a common tangent of the two.
    if let (Some((ra, ka, c1, r1)), Some((rb, kb, c2, r2))) = (&ca, &cb) {
        if ra.element() != rb.element() {
            let best = geom2::common_tangents(*c1, *r1, *c2, *r2)
                .into_iter()
                .filter(|(p, q)| geom2::contains(ka, *p) && geom2::contains(kb, *q))
                .min_by(|x, y| {
                    let cost = |t: &(DVec2, DVec2)| t.0.distance(a) + t.1.distance(b);
                    cost(x).total_cmp(&cost(y))
                });
            if let Some((p, q)) = best {
                if p.distance(a) <= reach && q.distance(b) <= reach {
                    return (p, q, Some(*ra), Some(*rb));
                }
            }
        }
    }
    // One end on a circle: the tangent from the other end.
    let from = |fixed: DVec2, moving: DVec2, on: &Option<(Ref, SketchEntity, DVec2, f64)>| {
        let (r, curve, c, radius) = on.as_ref()?;
        let t = geom2::tangent_points_from(fixed, *c, *radius)
            .into_iter()
            .filter(|t| geom2::contains(curve, *t) && t.distance(fixed) > geom2::EPS)
            .min_by(|x, y| x.distance(moving).total_cmp(&y.distance(moving)))?;
        (t.distance(moving) <= reach).then_some((t, *r))
    };
    if let Some((t, r)) = from(a, b, &cb) {
        return (a, t, None, Some(r));
    }
    if let Some((t, r)) = from(b, a, &ca) {
        return (t, b, Some(r), None);
    }
    (a, b, None, None)
}
