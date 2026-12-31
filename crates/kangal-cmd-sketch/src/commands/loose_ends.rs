// SPDX-License-Identifier: AGPL-3.0-or-later
//! Trim Loose Ends of Sketch Analysis (docs/design/sketch-options.md): where
//! elements cross, branch or end on one another, the arms that lead to a free
//! end are cut away, when just two arms are left then.

use super::modify::{linked, replace, Piece};
use crate::auto_constraint;
use crate::geom2;
use crate::sketch::{ConstraintKind, ElementId, Ref, Sketch, SketchEntity};
use crate::sketch_analysis::{Problem, ProblemKind, SKETCH_TOL};
use glam::DVec2;

/// May this problem have loose ends to trim?
pub(super) fn may_trim(problem: &Problem) -> bool {
    matches!(
        problem.kind,
        ProblemKind::Branching
            | ProblemKind::TJunction
            | ProblemKind::SelfIntersection
            | ProblemKind::CrossingProfiles
    )
}

/// An arm at the point: the element, and its end there.
type Arm = (ElementId, Ref);

/// The ends of the profile elements: reference, place, and the far end's.
fn ends_of(sketch: &Sketch) -> Vec<(ElementId, Ref, DVec2, DVec2)> {
    let mut out = Vec::new();
    for e in sketch.profile_elements() {
        if let Some((a, b)) = geom2::ends(&e.curve) {
            out.push((e.id, Ref::start(e.id), a, b));
            out.push((e.id, Ref::end(e.id), b, a));
        }
    }
    out
}

/// Does another element cross or touch `id` between its ends `a` and `b`, or
/// does its end `b` lie on another one? Then something hangs on it.
fn met(sketch: &Sketch, id: ElementId, a: DVec2, b: DVec2) -> bool {
    let Some(curve) = sketch.element(id).map(|e| &e.curve) else {
        return false;
    };
    let near = |p: DVec2, q: DVec2| p.distance(q) <= 10.0 * SKETCH_TOL;
    let inside = |p: DVec2| !near(p, a) && !near(p, b);
    sketch.profile_elements().iter().any(|o| {
        if o.id == id || matches!(o.curve, SketchEntity::Point { .. }) {
            return false;
        }
        let ends = geom2::ends(&o.curve);
        let ends_here = |p: DVec2| ends.is_some_and(|(s, e)| near(s, p) || near(e, p));
        let stem = |p: DVec2| inside(p) && geom2::distance(curve, p) <= SKETCH_TOL;
        geom2::intersections(curve, &o.curve)
            .into_iter()
            .any(inside)
            || ends.is_some_and(|(s, e)| stem(s) || stem(e))
            || (geom2::distance(&o.curve, b) <= SKETCH_TOL && !ends_here(b))
    })
}

/// The elements from the arm to a free end; `None` when it leads on into a
/// profile, a branching or a crossing: a side drawn past both its corners
/// is loose behind the corner only, though it ends freely both ways.
fn loose(
    sketch: &Sketch,
    ends: &[(ElementId, Ref, DVec2, DVec2)],
    arm: Arm,
) -> Option<Vec<ElementId>> {
    let mut chain = Vec::new();
    let (mut id, mut from) = arm;
    loop {
        chain.push(id);
        let (_, _, here, far) = *ends.iter().find(|e| e.0 == id && e.1 == from)?;
        if met(sketch, id, here, far) {
            return None;
        }
        let next: Vec<_> = ends
            .iter()
            .filter(|e| e.2.distance(far) <= SKETCH_TOL && !(e.0 == id && e.1 != from))
            .collect();
        match next[..] {
            [] => return Some(chain),
            [one] if !chain.contains(&one.0) => (id, from) = (one.0, one.1),
            _ => return None,
        }
    }
}

/// The sketch with the loose arms at the problem's point cut away; `None`
/// when what would stay is not one way through.
pub(super) fn trim(sketch: &Sketch, problem: &Problem) -> Option<Sketch> {
    if !may_trim(problem) {
        return None;
    }
    let mut out = sketch.clone();
    let (at, from) = (problem.at, out.next_constraint);
    for id in &problem.elements {
        let curve = out.element(*id)?.curve.clone();
        let passes = geom2::ends(&curve)
            .is_none_or(|(a, b)| a.distance(at) > SKETCH_TOL && b.distance(at) > SKETCH_TOL);
        if passes && !matches!(curve, SketchEntity::Point { .. }) {
            // A closed curve cut at one point only would go on as one.
            if curve.is_closed_curve() {
                return None;
            }
            replace(&mut out, *id, &Piece::split(&curve, &[at]));
        }
    }
    let ends = ends_of(&out);
    let arms: Vec<Arm> = ends
        .iter()
        .filter(|e| e.2.distance(at) <= 10.0 * SKETCH_TOL)
        .map(|e| (e.0, e.1))
        .collect();
    let (gone, kept): (Vec<_>, Vec<_>) = arms
        .iter()
        .map(|a| (*a, loose(&out, &ends, *a)))
        .partition(|(_, l)| l.is_some());
    let [(_, one), (_, other)] = [kept.first()?.0, kept.get(1)?.0];
    if kept.len() != 2 || gone.is_empty() {
        return None;
    }
    for id in gone.into_iter().filter_map(|(_, l)| l).flatten() {
        out.remove(id);
    }
    auto_constraint::add(&mut out, ConstraintKind::Coincident { a: one, b: other });
    linked::settle(&mut out, from);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;
    use crate::sketch::Support;
    use crate::sketch_analysis::analyse;

    fn sketch(lines: &[[f64; 4]]) -> Sketch {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        for l in lines {
            s.add(SketchEntity::Line {
                a: DVec2::new(l[0], l[1]),
                b: DVec2::new(l[2], l[3]),
            });
        }
        s
    }

    /// Trims at every problem that has loose ends until none has.
    fn trimmed(mut s: Sketch) -> Sketch {
        while let Some(next) = analyse(&s).problems.iter().find_map(|p| trim(&s, p)) {
            s = next;
        }
        s
    }

    #[test]
    fn sides_drawn_past_their_corners_become_one_rectangle() {
        let s = trimmed(sketch(&[
            [-3.0, 0.0, 33.0, 0.0],
            [30.0, -2.0, 30.0, 24.0],
            [35.0, 20.0, -1.0, 20.0],
            [0.0, 25.0, 0.0, -4.0],
        ]));
        assert_eq!(s.elements.len(), 4);
        let after = analyse(&s);
        assert!(after.problems.is_empty(), "{:?}", after.problems);
        assert_eq!(after.closed_profiles(), 1);
    }

    #[test]
    fn a_spur_on_a_corner_and_a_stem_on_a_side_go() {
        let plate = [
            [0.0, 0.0, 30.0, 0.0],
            [30.0, 0.0, 30.0, 20.0],
            [30.0, 20.0, 0.0, 20.0],
            [0.0, 20.0, 0.0, 0.0],
        ];
        let mut lines = plate.to_vec();
        lines.push([30.0, 20.0, 40.0, 28.0]);
        lines.push([40.0, 28.0, 45.0, 28.0]);
        lines.push([15.0, 0.0, 15.0, -9.0]);
        let s = trimmed(sketch(&lines));
        let after = analyse(&s);
        assert!(after.problems.is_empty(), "{:?}", after.problems);
        assert_eq!(after.closed_profiles(), 1);
    }

    #[test]
    fn two_profiles_that_cross_need_a_decision() {
        let square = |x: f64, y: f64| {
            [
                [x, y, x + 20.0, y],
                [x + 20.0, y, x + 20.0, y + 20.0],
                [x + 20.0, y + 20.0, x, y + 20.0],
                [x, y + 20.0, x, y],
            ]
        };
        let s = sketch(&[square(0.0, 0.0), square(10.0, 7.0)].concat());
        let found = analyse(&s);
        assert!(!found.problems.is_empty());
        assert!(found.problems.iter().all(|p| trim(&s, p).is_none()));
    }
}
