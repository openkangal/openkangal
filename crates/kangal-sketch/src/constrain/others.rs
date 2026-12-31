// SPDX-License-Identifier: AGPL-3.0-or-later
//! The other drawings that hold the same constraints: an element on the other
//! side of a line, inside instead of outside, turned the other way
//! (docs/design/sketch-clashes.md, "Other solutions").

use super::solve;
use crate::sketch::{Constraint, ConstraintKind, ElementId, Geom, Sketch, SketchEntity};
use glam::DVec2;
use kangal_solve::Status;

/// The most choices gone through, all of them together: 2^6 drawings.
const MOST: usize = 6;
/// Two drawings with all points nearer than this are the same (mm).
const SAME: f64 = 1e-6;

/// The other settings of the side a constraint keeps, or none.
fn flipped(kind: &ConstraintKind) -> Option<ConstraintKind> {
    use ConstraintKind::*;
    let mut out = kind.clone();
    match &mut out {
        Parallel { reversed, .. } => *reversed = !*reversed,
        Perpendicular { ccw, .. } | Symmetric { ccw, .. } => *ccw = !*ccw,
        // Two circles inside one another: which is inside goes by their
        // radii, so outside is the only other way.
        Tangent { side, .. } if *side == -2 => *side = 1,
        Tangent { side, .. } | Equidistant { side, .. } => *side = -*side,
        Distance { side, .. } | DirectedDistance { side, .. } => *side = -*side,
        Focus { second, .. } => *second = !*second,
        _ => return None,
    }
    Some(out)
}

fn touches(c: &Constraint, element: ElementId) -> bool {
    c.drives()
        && c.kind
            .refs()
            .iter()
            .any(|r| matches!(r.geom, Geom::Element(id) if id == element))
}

fn collapsed(sketch: &Sketch) -> bool {
    sketch.elements.iter().any(|e| match e.curve {
        SketchEntity::Line { a, b } => a.distance(b) < SAME,
        SketchEntity::Circle { radius, .. } => radius < SAME,
        SketchEntity::Arc { center, start, end } => {
            center.distance(start) < SAME || start.distance(end) < SAME
        }
        _ => false,
    })
}

fn points(sketch: &Sketch) -> Vec<DVec2> {
    let all = sketch.elements.iter().flat_map(|e| e.points());
    all.map(|(_, p)| p).collect()
}

fn apart(a: &Sketch, b: &Sketch) -> f64 {
    let pairs = points(a).into_iter().zip(points(b));
    pairs.fold(0.0, |d, (p, q)| d.max(p.distance(q)))
}

/// The other solutions for `element`, the nearest to the drawing as it is
/// first. Each keeps the choices it was found with, so it stays there.
pub fn others(sketch: &Sketch, element: ElementId) -> Vec<Sketch> {
    let choices: Vec<(usize, ConstraintKind)> = sketch
        .constraints
        .iter()
        .enumerate()
        .filter(|(_, c)| touches(c, element))
        .filter_map(|(i, c)| Some((i, flipped(&c.kind)?)))
        .take(MOST)
        .collect();
    let mut found: Vec<(f64, Sketch)> = Vec::new();
    for set in 1u32..1 << choices.len() {
        let mut trial = sketch.clone();
        for (k, (i, kind)) in choices.iter().enumerate() {
            if set >> k & 1 == 1 {
                trial.constraints[*i].kind = kind.clone();
            }
        }
        let solved = solve(&mut trial, &[]);
        if solved.status == Status::Inconsistent || collapsed(&trial) {
            continue;
        }
        let far = apart(sketch, &trial);
        if far > SAME && found.iter().all(|(_, f)| apart(f, &trial) > SAME) {
            found.push((far, trial));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|f| f.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constrain::on_current_branch;
    use crate::refs::FeatureId;
    use crate::sketch::{Ref, Support};

    /// A circle of 5 on the level axis and a line of 60 degrees through the
    /// origin has four centres.
    #[test]
    fn a_circle_on_two_lines_has_four_places() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let line = |b: DVec2| SketchEntity::Line { a: -b, b };
        let lines = [
            s.add(line(DVec2::new(40.0, 0.0))),
            s.add(line(DVec2::from_angle(60f64.to_radians()) * 40.0)),
        ];
        let root = 75f64.sqrt();
        let circle = s.add(SketchEntity::Circle {
            center: DVec2::new(root, 5.0),
            radius: 5.0,
        });
        for id in lines {
            let geom = Ref::curve(id);
            let kind = ConstraintKind::Fix {
                geom,
                values: Vec::new(),
            };
            let kind = on_current_branch(&s, kind);
            s.constrain(kind);
            let (a, b) = (geom, Ref::curve(circle));
            let kind = on_current_branch(&s, ConstraintKind::Tangent { a, b, side: 1 });
            s.constrain(kind);
        }
        s.constrain(ConstraintKind::Radius {
            circle: Ref::curve(circle),
            value: 5.0,
        });
        let found = others(&s, circle);
        let near = 5.0 / 3f64.sqrt();
        for want in [
            DVec2::new(-near, 5.0),
            DVec2::new(-root, -5.0),
            DVec2::new(near, -5.0),
        ] {
            let at = |f: &Sketch| f.point(&Ref::center(circle)).unwrap();
            assert!(found.iter().any(|f| at(f).distance(want) < 1e-6), "{want}");
        }
        assert_eq!(found.len(), 3);
        // The nearest first: two are equally far, 2 * 5 / sin 60 along either
        // line, and the one across the origin is 20 away.
        let from = DVec2::new(root, 5.0);
        let far = |f: &Sketch| f.point(&Ref::center(circle)).unwrap().distance(from);
        for (f, want) in found.iter().zip([2.0 * 2.0 * near, 2.0 * 2.0 * near, 20.0]) {
            assert!((far(f) - want).abs() < 1e-6, "{} {want}", far(f));
        }
    }

    #[test]
    fn what_has_no_side_has_no_other() {
        let mut s = Sketch::new(Support::Plane(FeatureId(1)));
        let id = s.add(SketchEntity::Line {
            a: DVec2::ZERO,
            b: DVec2::X,
        });
        s.constrain(ConstraintKind::Horizontal {
            line: Ref::curve(id),
        });
        assert!(others(&s, id).is_empty());
    }
}
