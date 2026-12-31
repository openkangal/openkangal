// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketch splines (docs/design/spline.md): how constraints name a spline's
//! interpolation points, and the end tangents a Tangency constraint sets.
//!
//! A spline element ([`SketchEntity::Spline`]) is an interpolating cubic
//! through its points. Each point is a solver point with two unknowns, so
//! coincidences, distances and Fix apply to it like to any other point. Its
//! first point is [`Part::Start`], an open spline's last point is
//! [`Part::End`], every other point is [`Part::Through`] with its index.
//!
//! The curve between the points is not a solver unknown; a point on it has an
//! unknown place along it (`constrain/free_curve.rs`). A Tangency between a spline end and a
//! line or arc that meets it there imposes the other curve's direction as the
//! spline's end tangent once the solver has placed the points
//! ([`apply_tangents`]).

use crate::curve_offset::FreeCurve;
use crate::sketch::{ConstraintKind, ElementId, Geom, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_kernel::spline_shape::{natural_handle, SplineForm, SplineHandle, SplineShape};

/// The references and positions of a spline's interpolation points.
pub fn point_refs(id: ElementId, points: &[DVec2], closed: bool) -> Vec<(Ref, DVec2)> {
    let n = points.len();
    points
        .iter()
        .enumerate()
        .map(|(k, &p)| {
            let part = if k == 0 {
                Part::Start
            } else if k + 1 == n && !closed {
                Part::End
            } else {
                Part::Through(k as u32)
            };
            (
                Ref {
                    geom: Geom::Element(id),
                    part,
                },
                p,
            )
        })
        .collect()
}

/// The references and tips of a spline's handles.
pub fn handle_refs(id: ElementId, shape: &SplineShape) -> Vec<(Ref, DVec2)> {
    shape
        .handles
        .iter()
        .map(|h| (handle_ref(id, h.point), h.tip))
        .collect()
}

/// The handle at the point with index `point`.
pub fn handle_ref(id: ElementId, point: u32) -> Ref {
    Ref {
        geom: Geom::Element(id),
        part: Part::Handle(point),
    }
}

/// The leg that fixes the direction of an open spline at its end `end`, as
/// the two points it runs between, along the curve: a handle, or the first
/// or last leg of the control polygon. `None` where the curve takes its own
/// direction.
pub fn leg(sketch: &Sketch, end: &Ref) -> Option<[Ref; 2]> {
    if !is_spline_end(sketch, end) {
        return None;
    }
    let id = end.element()?;
    let SketchEntity::Spline { points, shape, .. } = &sketch.element(id)?.curve else {
        return None;
    };
    let n = points.len();
    let k = point_index(end.part, n, false)?;
    if shape.form == SplineForm::Through {
        return shape.handle(k).map(|_| [*end, handle_ref(id, k as u32)]);
    }
    let refs = point_refs(id, points, false);
    let (from, to) = if k == 0 { (0, 1) } else { (n - 2, n - 1) };
    Some([refs[from].0, refs[to].0])
}

/// The tangency of `a` and `b` where a spline's end meets the other curve's:
/// the spline named by that end, so the tangency holds there. Other
/// tangencies as they are.
pub fn tangency_at_ends(sketch: &Sketch, a: Ref, b: Ref) -> (Ref, Ref) {
    let Some((p, q)) = crate::constrain::joint(sketch, &a, &b) else {
        return (a, b);
    };
    let named = |r: Ref, end: Ref| {
        if is_spline_end(sketch, &end) {
            end
        } else {
            r
        }
    };
    (named(a, p), named(b, q))
}

/// The index in `points` (of length `n`) of the point `part` names.
pub fn point_index(part: Part, n: usize, closed: bool) -> Option<usize> {
    let last = if closed { n } else { n.saturating_sub(1) };
    match part {
        Part::Start if n > 0 => Some(0),
        Part::End if !closed && n > 1 => Some(n - 1),
        Part::Through(k) if k >= 1 && (k as usize) < last => Some(k as usize),
        _ => None,
    }
}

/// Is `r` an end of a spline element of `sketch` (its first point, or an
/// open spline's last)?
pub fn is_spline_end(sketch: &Sketch, r: &Ref) -> bool {
    let Some(e) = r.element().and_then(|id| sketch.element(id)) else {
        return false;
    };
    match &e.curve {
        SketchEntity::Spline { closed, .. } => !closed && matches!(r.part, Part::Start | Part::End),
        _ => false,
    }
}

/// The unit direction in which `curve` runs at its end `part`, and whether
/// the curve leaves (`Start`) or arrives (`End`) there.
pub fn travel(curve: &SketchEntity, part: Part) -> Option<DVec2> {
    let d = match (curve, part) {
        (SketchEntity::Line { a, b }, Part::Start | Part::End) => *b - *a,
        // Arcs run counter-clockwise from start to end.
        (SketchEntity::Arc { center, start, .. }, Part::Start) => (*start - *center).perp(),
        (SketchEntity::Arc { center, end, .. }, Part::End) => (*end - *center).perp(),
        (
            SketchEntity::Spline { closed: false, .. } | SketchEntity::Ellipse { arc: Some(_), .. },
            Part::Start | Part::End,
        ) => {
            let free = FreeCurve::of(curve)?;
            let [a, b] = free.domain();
            free.tangent(if part == Part::Start { a } else { b })
        }
        _ => return None,
    };
    (d.length() > 1e-12).then(|| d.normalize())
}

/// The direction a Tangency between spline end `end` and `other` imposes on
/// the spline at that end, in the spline's own running direction (pointing
/// along the curve from its first to its last point). `None` when the
/// constraint is not of that kind.
fn imposed(sketch: &Sketch, end: &Ref, other: &Ref) -> Option<(ElementId, Part, DVec2)> {
    let (id, joint) = meeting(sketch, end, other)?;
    let d = travel(&sketch.element(other.element()?)?.curve, joint)?;
    Some((id, end.part, if runs_on(joint, end.part) { d } else { -d }))
}

/// Does a spline continue the other curve in its own direction: it leaves
/// where the other arrives, or the reverse?
fn runs_on(joint: Part, end: Part) -> bool {
    joint != end
}

/// The spline `end` belongs to, and the end of the other curve it meets.
fn meeting(sketch: &Sketch, end: &Ref, other: &Ref) -> Option<(ElementId, Part)> {
    let id = end.element()?;
    let p = sketch.point(end)?;
    // The other curve's end at the joint.
    let joint = [Part::Start, Part::End].into_iter().find(|&part| {
        let r = Ref {
            geom: other.geom,
            part,
        };
        sketch
            .point(&r)
            .is_some_and(|q| q.distance(p) <= 1e-6 * (1.0 + p.length()))
    })?;
    Some((id, joint))
}

/// The curvature `curve` has at its end `part` in its running direction,
/// positive turning left.
fn curvature_at(curve: &SketchEntity, part: Part) -> Option<f64> {
    Some(match curve {
        SketchEntity::Line { .. } => 0.0,
        SketchEntity::Arc { center, start, .. } => 1.0 / start.distance(*center).max(1.0e-9),
        SketchEntity::Spline { .. } | SketchEntity::Ellipse { .. } => {
            let free = FreeCurve::of(curve)?;
            let [a, b] = free.domain();
            free.curvature(if part == Part::Start { a } else { b })
        }
        _ => return None,
    })
}

/// Gives the spline a handle at `end`, in the direction of what it meets
/// there, for a curvature to be set at. Nothing changes where it has one or
/// the spline is given by control points.
pub fn hold_end(sketch: &mut Sketch, end: &Ref, other: &Ref) {
    if !is_spline_end(sketch, end) || leg(sketch, end).is_some() {
        return;
    }
    let towards = imposed(sketch, end, other).map(|t| t.2);
    let Some(e) = (sketch.elements.iter_mut()).find(|e| Some(e.id) == end.element()) else {
        return;
    };
    let own = travel(&e.curve, end.part);
    let SketchEntity::Spline { points, shape, .. } = &mut e.curve else {
        return;
    };
    let (Some(dir), Some(k)) = (towards.or(own), point_index(end.part, points.len(), false)) else {
        return;
    };
    shape.handles.push(SplineHandle {
        point: k as u32,
        tip: points[k] + dir * natural_handle(points, false, k),
        curvature: None,
    });
}

/// Sets the curvature of every spline end that continues another curve
/// (`ConstraintKind::SameCurvature`).
fn apply_curvatures(sketch: &mut Sketch) {
    let mut set = Vec::new();
    for c in sketch.constraints.iter().filter(|c| c.drives()) {
        let ConstraintKind::SameCurvature { end, other } = &c.kind else {
            continue;
        };
        let bend = meeting(sketch, end, other).and_then(|(id, joint)| {
            let curve = &sketch.element(other.element()?)?.curve;
            let k = curvature_at(curve, joint)?;
            Some((id, if runs_on(joint, end.part) { k } else { -k }))
        });
        if let Some((id, k)) = bend {
            set.push((id, end.part, k));
        }
    }
    for (id, part, k) in set {
        let Some(e) = sketch.elements.iter_mut().find(|e| e.id == id) else {
            continue;
        };
        if let SketchEntity::Spline { points, shape, .. } = &mut e.curve {
            let at = point_index(part, points.len(), false);
            for h in &mut shape.handles {
                if Some(h.point as usize) == at && h.curvature != Some(k) {
                    h.curvature = Some(k);
                }
            }
        }
    }
}

/// Sets every spline's end tangents from the Tangency constraints on its ends
/// (and clears those no constraint sets). Run after the solver has moved the
/// points; the curve is then interpolated with the new tangents.
pub fn apply_tangents(sketch: &mut Sketch) {
    let mut set: Vec<(ElementId, Part, DVec2)> = Vec::new();
    for c in sketch.constraints.iter().filter(|c| c.drives()) {
        let ConstraintKind::Tangent { a, b, .. } = &c.kind else {
            continue;
        };
        // A leg sets its end's direction itself (`constrain::spline_end`).
        // Of two splines without one the first follows the second.
        for (end, other) in [(a, b), (b, a)] {
            if is_spline_end(sketch, end) && leg(sketch, end).is_none() {
                if let Some(t) = imposed(sketch, end, other) {
                    set.push(t);
                    break;
                }
            }
        }
    }
    for e in &mut sketch.elements {
        if let SketchEntity::Spline {
            closed: false,
            start_tangent,
            end_tangent,
            ..
        } = &mut e.curve
        {
            let find = |part: Part| {
                set.iter()
                    .find(|(id, p, _)| *id == e.id && *p == part)
                    .map(|t| t.2)
            };
            *start_tangent = find(Part::Start);
            *end_tangent = find(Part::End);
        }
    }
    apply_curvatures(sketch);
    offset_tangents(sketch);
}

/// The fitted offset of a spline or ellipse leaves its ends in the source's
/// direction there.
fn offset_tangents(sketch: &mut Sketch) {
    let mut set = Vec::new();
    for c in sketch.constraints.iter().filter(|c| c.drives()) {
        let ConstraintKind::Offset { links, .. } = &c.kind else {
            continue;
        };
        for link in links {
            let curve = |r: &Ref| Some(&sketch.element(r.element()?)?.curve);
            let (Some(source), Some(SketchEntity::Spline { points, closed, .. })) = (
                curve(&link.source).and_then(FreeCurve::of),
                curve(&link.copy),
            ) else {
                continue;
            };
            if let (false, Some(first), Some(last), Some(id)) =
                (*closed, points.first(), points.last(), link.copy.element())
            {
                let at = |p: DVec2| source.tangent(source.project(p));
                set.push((id, at(*first), at(*last)));
            }
        }
    }
    for (id, first, last) in set {
        if let Some(e) = sketch.elements.iter_mut().find(|e| e.id == id) {
            if let SketchEntity::Spline {
                start_tangent,
                end_tangent,
                ..
            } = &mut e.curve
            {
                *start_tangent = Some(first);
                *end_tangent = Some(last);
            }
        }
    }
}

/// Is the Tangency `kind` one at a spline's end (to a line, an arc or
/// another spline's end)? Where the spline has no leg there the solver adds
/// no equations for it.
pub fn is_spline_tangency(sketch: &Sketch, kind: &ConstraintKind) -> bool {
    let (a, b) = match kind {
        ConstraintKind::Tangent { a, b, .. } => (a, b),
        ConstraintKind::SameCurvature { .. } => return true,
        _ => return false,
    };
    let straight = |r: &Ref| {
        r.element()
            .and_then(|id| sketch.element(id))
            .is_some_and(|e| {
                matches!(
                    e.curve,
                    SketchEntity::Line { .. }
                        | SketchEntity::Arc { .. }
                        | SketchEntity::Ellipse { arc: Some(_), .. }
                )
            })
    };
    let end = |r: &Ref| is_spline_end(sketch, r);
    end(a) && (end(b) || straight(b)) || end(b) && straight(a)
}

/// Every constraint reference to `from` now refers to `to` (a spline's last
/// point becomes an interior one when a point is appended, or when it
/// closes).
pub fn rename_ref(sketch: &mut Sketch, from: Ref, to: Ref) {
    use ConstraintKind::*;
    let f = |r: &mut Ref| {
        if *r == from {
            *r = to;
        }
    };
    for c in &mut sketch.constraints {
        match &mut c.kind {
            Coincident { a, b }
            | Parallel { a, b, .. }
            | Perpendicular { a, b, .. }
            | Tangent { a, b, .. }
            | Concentric { a, b }
            | Equal { a, b }
            | Distance { a, b, .. }
            | DirectedDistance { a, b, .. }
            | Angle { a, b, .. } => {
                f(a);
                f(b);
            }
            Horizontal { line } | Vertical { line } | Length { line, .. } => f(line),
            ArcAngle { arc, .. } => f(arc),
            SemiMajor { ellipse, .. } | SemiMinor { ellipse, .. } => f(ellipse),
            FixTogether { elements, .. } | ChainLength { elements, .. } => {
                elements.iter_mut().for_each(|r| f(r));
            }
            Pattern {
                source,
                copies,
                layout,
            } => {
                source.iter_mut().for_each(|r| f(r));
                for c in copies {
                    c.elements.iter_mut().for_each(|r| f(r));
                }
                layout.map(f);
            }
            Midpoint { point, line } => {
                f(point);
                f(line);
            }
            Symmetric { a, b, axis, .. } => {
                f(a);
                f(b);
                f(axis);
            }
            Equidistant { point, a, b, .. } => {
                f(point);
                f(a);
                f(b);
            }
            Focus { point, ellipse, .. } => {
                f(point);
                f(ellipse);
            }
            SameCurvature { end, other } => {
                f(end);
                f(other);
            }
            Fix { geom, .. } => f(geom),
            Radius { circle, .. } | Diameter { circle, .. } => f(circle),
            Offset { links, .. } => {
                for l in links {
                    f(&mut l.source);
                    f(&mut l.copy);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refs::FeatureId;
    use crate::sketch::Support;

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    #[test]
    fn open_and_closed_splines_name_their_points() {
        let pts = [v(0.0, 0.0), v(1.0, 2.0), v(3.0, 1.0)];
        let id = ElementId(4);
        let open: Vec<Part> = point_refs(id, &pts, false)
            .iter()
            .map(|r| r.0.part)
            .collect();
        assert_eq!(open, [Part::Start, Part::Through(1), Part::End]);
        let closed: Vec<Part> = point_refs(id, &pts, true)
            .iter()
            .map(|r| r.0.part)
            .collect();
        assert_eq!(closed, [Part::Start, Part::Through(1), Part::Through(2)]);
        assert_eq!(point_index(Part::End, 3, false), Some(2));
        assert_eq!(point_index(Part::End, 3, true), None);
        assert_eq!(point_index(Part::Through(2), 3, false), None);
        assert_eq!(point_index(Part::Through(2), 3, true), Some(2));
        assert_eq!(point_index(Part::Center, 3, true), None);
    }

    #[test]
    fn tangency_to_a_line_sets_the_end_tangent() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let line = s.add(SketchEntity::Line {
            a: v(-5.0, 0.0),
            b: v(0.0, 0.0),
        });
        let spline = s.add(SketchEntity::Spline {
            points: vec![v(0.0, 0.0), v(4.0, 3.0), v(8.0, 0.0)],
            closed: false,
            start_tangent: None,
            end_tangent: None,
            shape: Default::default(),
        });
        let kind = ConstraintKind::Tangent {
            a: Ref::curve(line),
            b: Ref::start(spline),
            side: 1,
        };
        assert!(is_spline_tangency(&s, &kind));
        s.constrain(kind);
        apply_tangents(&mut s);
        let SketchEntity::Spline {
            start_tangent,
            end_tangent,
            ..
        } = &s.element(spline).unwrap().curve
        else {
            panic!()
        };
        assert_eq!(*start_tangent, Some(DVec2::X));
        assert_eq!(*end_tangent, None);
    }
}
