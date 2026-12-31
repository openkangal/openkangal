// SPDX-License-Identifier: AGPL-3.0-or-later
//! Change Sketch Support with the geometry left where it is
//! (docs/design/sketch-support.md, "Keep the place"): the elements get the
//! coordinates of the new frame for the place they had. Between planes that
//! are not parallel they are turned over the least way, so shapes keep their
//! size.

use crate::constrain::{measure, on_current_branch, solve};
use crate::geom2;
use crate::sketch::{Constraint, ConstraintKind, Geom, Measure, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_kernel::geom::Plane;

/// Where the points of a sketch on `from` lie on `to`, and whether it turns
/// over.
struct Move {
    origin: DVec2,
    x: DVec2,
    y: DVec2,
    flips: bool,
}

impl Move {
    fn between(from: &Plane, to: &Plane) -> Move {
        let on = |v: glam::DVec3| DVec2::new(v.dot(to.x), v.dot(to.y));
        let turned = from.x.cross(from.y).dot(to.x.cross(to.y));
        let flips = turned < -1.0e-9;
        let over = |x: DVec2| if flips { -x.perp() } else { x.perp() };
        let (h, v) = (on(from.x), on(from.y));
        // The axis that keeps more of its length says how it turns.
        let x = if h.length() >= v.length() {
            h.normalize_or(DVec2::X)
        } else {
            let y = v.normalize_or(DVec2::Y);
            if flips {
                y.perp()
            } else {
                -y.perp()
            }
        };
        Move {
            origin: on(from.origin - to.origin),
            x,
            y: over(x),
            flips,
        }
    }

    fn point(&self, p: DVec2) -> DVec2 {
        self.origin + self.x * p.x + self.y * p.y
    }
}

/// Does the constraint speak of the axes or the origin of the sketch, which
/// the elements move against?
fn of_the_frame(kind: &ConstraintKind) -> bool {
    matches!(
        kind,
        ConstraintKind::Horizontal { .. }
            | ConstraintKind::Vertical { .. }
            | ConstraintKind::DirectedDistance { .. }
    ) || kind.refs().iter().any(|r| r.element().is_none())
}

/// What `kind` becomes when H and V change places.
fn quarter(kind: &ConstraintKind) -> ConstraintKind {
    use ConstraintKind::*;
    let turn = |r: Ref| Ref {
        geom: match r.geom {
            Geom::HAxis => Geom::VAxis,
            Geom::VAxis => Geom::HAxis,
            other => other,
        },
        ..r
    };
    let mut out = kind.clone();
    match &mut out {
        Horizontal { line } => return Vertical { line: *line },
        Vertical { line } => return Horizontal { line: *line },
        DirectedDistance { dir, .. } => {
            *dir = match dir {
                Measure::Horizontal => Measure::Vertical,
                Measure::Vertical => Measure::Horizontal,
            }
        }
        Coincident { a, b }
        | Parallel { a, b, .. }
        | Perpendicular { a, b, .. }
        | Tangent { a, b, .. }
        | Distance { a, b, .. }
        | Angle { a, b, .. } => {
            *a = turn(*a);
            *b = turn(*b);
        }
        Symmetric { axis, .. } => *axis = turn(*axis),
        _ => {}
    }
    out
}

/// `kind` as the elements of `sketch` stand, a dimension at its measured
/// value.
fn renewed(sketch: &Sketch, kind: ConstraintKind) -> ConstraintKind {
    let mut kind = on_current_branch(sketch, kind);
    if let (Some(before), Some(now)) = (kind.value(), measure(sketch, &kind)) {
        let angle = matches!(kind, ConstraintKind::Angle { .. });
        let now = if angle { now } else { now.abs() };
        // A typed number stays the number typed.
        if (before - now).abs() > 1.0e-9 {
            kind.set_value(now);
        }
    }
    kind
}

/// Do the elements stand as `kind` wants them?
fn holds(sketch: &Sketch, kind: &ConstraintKind) -> bool {
    let mut trial = sketch.clone();
    trial.constraints.clear();
    trial.constrain(kind.clone());
    solve(&mut trial, &[]);
    let near = |a: &SketchEntity, b: &SketchEntity| {
        let far = |p: DVec2, q: DVec2| p.distance(q) > 1.0e-6;
        let ends = |c| geom2::ends(c).unwrap_or_default();
        let ((a0, a1), (b0, b1)) = (ends(a), ends(b));
        let round = match (geom2::circle_of(a), geom2::circle_of(b)) {
            (Some((c, r)), Some((d, s))) => !far(c, d) && (r - s).abs() <= 1.0e-6,
            _ => true,
        };
        round && !far(a0, b0) && !far(a1, b1)
    };
    let mut pairs = sketch.elements.iter().zip(&trial.elements);
    pairs.all(|(a, b)| near(&a.curve, &b.curve))
}

/// `sketch` moved from the frame `from` to the frame `to` with its elements
/// left in place, and how many constraints to the axes no longer fit and went.
pub(super) fn kept(sketch: &Sketch, from: &Plane, to: &Plane) -> (Sketch, usize) {
    let to_new = Move::between(from, to);
    let mut out = sketch.clone();
    for e in &mut out.elements {
        e.curve = geom2::map_curve(&e.curve, |p| to_new.point(p), to_new.flips);
    }
    let all = std::mem::take(&mut out.constraints);
    let count = all.len();
    let fits = |c: &Constraint| -> Option<ConstraintKind> {
        let own = renewed(&out, c.kind.clone());
        if !of_the_frame(&own) || holds(&out, &own) {
            return Some(own);
        }
        let turned = renewed(&out, quarter(&c.kind));
        holds(&out, &turned).then_some(turned)
    };
    let left: Vec<Constraint> = all
        .into_iter()
        .filter_map(|c| fits(&c).map(|kind| Constraint { kind, ..c }))
        .collect();
    out.constraints = left;
    let gone = count - out.constraints.len();
    (out, gone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;
    use crate::sketch::Support;
    use glam::DVec3;

    fn sample() -> Sketch {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let line = s.add(SketchEntity::Line {
            a: DVec2::new(10.0, 5.0),
            b: DVec2::new(30.0, 5.0),
        });
        s.add(SketchEntity::Arc {
            center: DVec2::new(30.0, 10.0),
            start: DVec2::new(30.0, 5.0),
            end: DVec2::new(35.0, 10.0),
        });
        let line = Ref::curve(line);
        s.constrain(ConstraintKind::Horizontal { line });
        s.constrain(ConstraintKind::Length { line, value: 20.0 });
        s
    }

    /// The places of the ends of every element in the part.
    fn places(s: &Sketch, on: &Plane) -> Vec<DVec3> {
        let ends = s.elements.iter().filter_map(|e| geom2::ends(&e.curve));
        ends.flat_map(|(a, b)| [on.point(a, 0.0), on.point(b, 0.0)])
            .collect()
    }

    #[test]
    fn on_a_parallel_plane_turned_and_flipped_nothing_moves_across() {
        let from = Plane::XY;
        let s = sample();
        for degrees in [0.0, 90.0, 37.0] {
            for sign in [1.0, -1.0] {
                let (sin, cos) = f64::to_radians(degrees).sin_cos();
                let to = Plane {
                    origin: DVec3::new(7.0, -3.0, 12.0),
                    x: DVec3::new(cos, sin, 0.0),
                    y: DVec3::new(-sin, cos, 0.0) * sign,
                };
                let (new, gone) = kept(&s, &from, &to);
                let (old, now) = (places(&s, &from), places(&new, &to));
                // An arc that turns over runs the other way: its ends change.
                let there = |p: &DVec3| {
                    let p = *p + DVec3::Z * 12.0;
                    now.iter().any(|q| q.distance(p) < 1e-9)
                };
                assert!(old.iter().all(there), "{degrees} {sign}: {old:?} {now:?}");
                // Level only at a right angle, then as Vertical.
                assert_eq!(gone, usize::from(degrees == 37.0));
                let solved = solve(&mut new.clone(), &[]);
                assert!(solved.conflicting.is_empty());
            }
        }
    }

    #[test]
    fn over_an_edge_shapes_keep_their_size() {
        let s = sample();
        let (new, _) = kept(&s, &Plane::XY, &Plane::ZX);
        for (a, b) in s.elements.iter().zip(&new.elements) {
            let long = |c| geom2::ends(c).map(|(p, q)| p.distance(q)).unwrap();
            assert!((long(&a.curve) - long(&b.curve)).abs() < 1e-9);
        }
    }
}
