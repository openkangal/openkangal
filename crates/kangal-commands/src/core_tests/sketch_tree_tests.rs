// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `sketch_tree` with the built-in modules installed.

use crate::doc::FeatureId;
use crate::sketch::{ConstraintKind, Ref, Support};
use crate::sketch::{Sketch, SketchEntity};
use crate::sketch_tree::*;
use glam::DVec2;

#[test]
fn a_sketch_lists_its_axis_geometry_and_constraints() {
    let mut s = Sketch::new(Support::Plane(FeatureId(1)));
    let line = s.add(SketchEntity::Line {
        a: DVec2::ZERO,
        b: DVec2::new(10.0, 0.0),
    });
    let circle = s.add(SketchEntity::Circle {
        center: DVec2::new(5.0, 5.0),
        radius: 2.0,
    });
    s.constrain(ConstraintKind::Horizontal {
        line: Ref::curve(line),
    });
    s.constrain(ConstraintKind::Radius {
        circle: Ref::curve(circle),
        value: 2.0,
    });
    let rows = rows(&s, crate::i18n::Lang::En);
    let names: Vec<(usize, &str)> = rows.iter().map(|r| (r.depth, r.name.as_str())).collect();
    assert_eq!(
        names,
        [
            (1, "AbsoluteAxis"),
            (2, "Origin"),
            (2, "HDirection"),
            (2, "VDirection"),
            (1, "Geometry"),
            (2, "Line.1"),
            (2, "Circle.2"),
            (1, "Constraints"),
            (2, "Parallelism.1"),
            (2, "Radius.2"),
        ]
    );
    assert!(rows[0].node.is_group() && !rows[1].node.is_group());
}

#[test]
fn an_empty_sketch_has_only_its_axis() {
    let s = Sketch::new(Support::Plane(FeatureId(1)));
    let rows = rows(&s, crate::i18n::Lang::En);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].node, SketchNode::AbsoluteAxis);
}
