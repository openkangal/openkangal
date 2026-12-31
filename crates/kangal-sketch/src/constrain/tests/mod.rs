// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the sketch constraints: shared sketches and helpers.

mod arcs;
mod conformance;
mod kinds;
mod solving;

use super::*;
use crate::refs::FeatureId;
use crate::sketch::Support;

fn line(s: &mut Sketch, a: (f64, f64), b: (f64, f64)) -> ElementId {
    s.add(SketchEntity::Line {
        a: DVec2::new(a.0, a.1),
        b: DVec2::new(b.0, b.1),
    })
}

fn circle(s: &mut Sketch, c: (f64, f64), r: f64) -> ElementId {
    s.add(SketchEntity::Circle {
        center: DVec2::new(c.0, c.1),
        radius: r,
    })
}

fn add(s: &mut Sketch, kind: ConstraintKind) -> ConstraintId {
    let kind = on_current_branch(s, kind);
    s.constrain(kind)
}

fn ends(s: &Sketch, id: ElementId) -> (DVec2, DVec2) {
    match s.element(id).unwrap().curve {
        SketchEntity::Line { a, b } => (a, b),
        _ => panic!("not a line"),
    }
}

fn circ(s: &Sketch, id: ElementId) -> (DVec2, f64) {
    match s.element(id).unwrap().curve {
        SketchEntity::Circle { center, radius } => (center, radius),
        _ => panic!("not a circle"),
    }
}

fn sketch() -> Sketch {
    Sketch::new(Support::Plane(FeatureId(1)))
}

/// A rectangle drawn roughly, closed by coincidences, made horizontal /
/// vertical, its corner at the origin and dimensioned 40 x 20.
fn rectangle() -> (Sketch, [ElementId; 4]) {
    let mut s = sketch();
    let l = [
        line(&mut s, (0.3, -0.2), (38.0, 1.0)),
        line(&mut s, (39.0, 0.5), (41.0, 19.0)),
        line(&mut s, (40.5, 21.0), (1.0, 20.5)),
        line(&mut s, (-0.4, 19.5), (0.2, 0.4)),
    ];
    for i in 0..4 {
        add(
            &mut s,
            ConstraintKind::Coincident {
                a: Ref::end(l[i]),
                b: Ref::start(l[(i + 1) % 4]),
            },
        );
    }
    for (i, id) in l.iter().enumerate() {
        let line = Ref::curve(*id);
        add(
            &mut s,
            if i % 2 == 0 {
                ConstraintKind::Horizontal { line }
            } else {
                ConstraintKind::Vertical { line }
            },
        );
    }
    (s, l)
}

fn line_curve(a: (f64, f64), b: (f64, f64)) -> SketchEntity {
    SketchEntity::Line {
        a: DVec2::new(a.0, a.1),
        b: DVec2::new(b.0, b.1),
    }
}

fn point(s: &mut Sketch, p: (f64, f64)) -> ElementId {
    s.add(SketchEntity::Point {
        p: DVec2::new(p.0, p.1),
    })
}
