// SPDX-License-Identifier: AGPL-3.0-or-later
//! The length of a chain of elements as one size (`ConstraintKind::
//! ChainLength`): belts, wires, sheet blanks (docs/design/sketch-clashes.md,
//! "Length of a chain").

use super::free_curve::curve_length;
use super::model::Model;
use super::{sweep, DEGENERATE_TOL};
use crate::curve_offset::FreeCurve;
use crate::geom2;
use crate::sketch::{Part, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_solve::{Affine, Kind};

/// The length of a line, an arc or an open spline; others have no part in a
/// chain.
pub fn length_of(curve: &SketchEntity) -> Option<f64> {
    match *curve {
        SketchEntity::Line { a, b } => Some(a.distance(b)),
        SketchEntity::Arc { center, start, end } => {
            Some(start.distance(center) * sweep(center, start, end))
        }
        SketchEntity::Spline { closed: false, .. } => Some(FreeCurve::of(curve)?.length()),
        _ => None,
    }
}

/// The curves of `elements`, whole and measurable ones only.
fn curves(sketch: &Sketch, elements: &[Ref]) -> Option<Vec<SketchEntity>> {
    elements
        .iter()
        .map(|r| {
            let id = r.element().filter(|_| r.part == Part::Curve)?;
            let e = sketch.element(id).filter(|e| !e.infinite)?;
            length_of(&e.curve)?;
            Some(e.curve.clone())
        })
        .collect()
}

/// Do two or more elements run from end to end, in any order: one open or
/// closed chain without a branch or a gap?
pub fn is_chain(sketch: &Sketch, elements: &[Ref]) -> bool {
    let Some(curves) = curves(sketch, elements).filter(|c| c.len() > 1) else {
        return false;
    };
    let ends: Vec<(DVec2, DVec2)> = curves.iter().filter_map(geom2::ends).collect();
    let near = |p: DVec2, q: DVec2| p.distance(q) <= 10.0 * DEGENERATE_TOL;
    // At most one other end at every end.
    let places: Vec<DVec2> = ends.iter().flat_map(|(a, b)| [*a, *b]).collect();
    if places
        .iter()
        .any(|p| places.iter().filter(|q| near(*p, **q)).count() > 2)
    {
        return false;
    }
    // Everything is reached from the first.
    let mut reached = vec![false; ends.len()];
    let mut next = vec![0];
    while let Some(k) = next.pop() {
        if std::mem::replace(&mut reached[k], true) {
            continue;
        }
        let (a, b) = ends[k];
        next.extend((0..ends.len()).filter(|&j| {
            let (c, d) = ends[j];
            !reached[j] && [near(a, c), near(a, d), near(b, c), near(b, d)].contains(&true)
        }));
    }
    reached.into_iter().all(|r| r)
}

/// The length of the elements together.
pub(super) fn measured(sketch: &Sketch, elements: &[Ref]) -> Option<f64> {
    let curves = curves(sketch, elements)?;
    curves.iter().map(length_of).sum()
}

/// The length written at the middle of the chain's middle element: the point
/// and the direction there.
pub fn middle(sketch: &Sketch, elements: &[Ref]) -> Option<(DVec2, DVec2)> {
    let at = elements.get(elements.len() / 2)?.element()?;
    let curve = &sketch.element(at)?.curve;
    let (a, b) = geom2::ends(curve)?;
    let point = match *curve {
        SketchEntity::Arc { center, start, end } => {
            let half = sweep(center, start, end) / 2.0;
            center + DVec2::from_angle(half).rotate(start - center)
        }
        SketchEntity::Spline { .. } => {
            let free = FreeCurve::of(curve)?;
            let [t0, t1] = free.domain();
            free.point((t0 + t1) / 2.0)
        }
        _ => (a + b) / 2.0,
    };
    Some((point, (b - a).try_normalize().unwrap_or(DVec2::X)))
}

/// One equation: the lengths together are `value`.
pub(super) fn equation(m: &Model, elements: &[Ref], value: f64) -> Option<Kind> {
    let none = || Affine::value(0.0);
    let parts = elements
        .iter()
        .map(|r| {
            if let Some((center, start, end)) = m.arc(r) {
                let d = none();
                return Some(Kind::ArcLength {
                    center,
                    start,
                    end,
                    d,
                });
            }
            if let Some((p, q)) = r.element().and_then(|_| m.line(r)) {
                return Some(Kind::Distance { p, q, d: none() });
            }
            curve_length(m, r)
        })
        .collect::<Option<Vec<Kind>>>()?;
    (!parts.is_empty()).then(|| Kind::Sum {
        parts,
        d: Affine::value(value),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constrain::{measure, on_current_branch, solve};
    use crate::sketch::{ConstraintKind, ElementId, Support};
    use kangal_solve::Status;
    use std::f64::consts::PI;

    /// An open belt round two pulleys of radius 20 that touch the lines
    /// between them, `apart` mm from centre to centre, joined and tangent;
    /// the first pulley stays, the second runs along x.
    fn belt(apart: f64) -> (Sketch, Vec<Ref>, [ElementId; 2]) {
        let mut s = Sketch::new(Support::Plane(crate::refs::FeatureId(1)));
        let v = DVec2::new;
        let r = 20.0;
        let line = |a, b| SketchEntity::Line { a, b };
        let arc = |center, start, end| SketchEntity::Arc { center, start, end };
        let below = s.add(line(v(0.0, -r), v(apart, -r)));
        let right = s.add(arc(v(apart, 0.0), v(apart, -r), v(apart, r)));
        let above = s.add(line(v(apart, r), v(0.0, r)));
        let left = s.add(arc(v(0.0, 0.0), v(0.0, r), v(0.0, -r)));
        let ids = [below, right, above, left];
        for k in 0..4 {
            let (a, b) = (Ref::end(ids[k]), Ref::start(ids[(k + 1) % 4]));
            s.constrain(ConstraintKind::Coincident { a, b });
        }
        for (l, c) in [(below, right), (above, right), (above, left), (below, left)] {
            let (a, b) = (Ref::curve(l), Ref::curve(c));
            let touch = on_current_branch(&s, ConstraintKind::Tangent { a, b, side: 1 });
            s.constrain(touch);
        }
        for c in [left, right] {
            let circle = Ref::curve(c);
            s.constrain(ConstraintKind::Radius { circle, value: r });
        }
        let (a, b) = (Ref::center(left), Ref::ORIGIN);
        s.constrain(ConstraintKind::Coincident { a, b });
        let (a, b) = (Ref::center(right), Ref::H_AXIS);
        s.constrain(ConstraintKind::Coincident { a, b });
        let chain = ids.iter().map(|id| Ref::curve(*id)).collect();
        (s, chain, [left, right])
    }

    /// By hand: 400 = 2 e + 2 pi 20, so the centres are 200 - 20 pi apart.
    #[test]
    fn a_belt_of_400_puts_its_pulleys_apart() {
        let (mut s, chain, [_, right]) = belt(120.0);
        assert!(is_chain(&s, &chain));
        let kind = ConstraintKind::ChainLength {
            elements: chain,
            value: 400.0,
        };
        let now = measure(&s, &kind).unwrap();
        assert!((now - (240.0 + 40.0 * PI)).abs() < 1e-9);
        s.constrain(kind);
        let solved = solve(&mut s, &[]);
        assert_ne!(solved.status, Status::Inconsistent, "{solved:?}");
        let c = s.point(&Ref::center(right)).unwrap();
        assert!((c.x - 137.168_146_928).abs() < 1e-7, "{c}");
        assert!(c.y.abs() < 1e-9);
    }

    #[test]
    fn a_gap_or_a_branch_is_no_chain() {
        let mut s = Sketch::new(Support::Plane(crate::refs::FeatureId(1)));
        let mut line = |a: [f64; 2], b: [f64; 2]| {
            Ref::curve(s.add(SketchEntity::Line {
                a: a.into(),
                b: b.into(),
            }))
        };
        let one = line([0.0, 0.0], [10.0, 0.0]);
        let two = line([10.0, 0.0], [10.0, 5.0]);
        let branch = line([10.0, 0.0], [20.0, 0.0]);
        let apart = line([30.0, 0.0], [40.0, 0.0]);
        assert!(is_chain(&s, &[two, one]));
        assert!(!is_chain(&s, &[one]));
        assert!(!is_chain(&s, &[one, two, branch]));
        assert!(!is_chain(&s, &[one, two, apart]));
    }
}
