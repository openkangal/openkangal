// SPDX-License-Identifier: AGPL-3.0-or-later
//! Copy with Middle Sizes (docs/design/middle-sizes.md): a shaft made at the
//! middle of its limits beside the one that was typed.

use crate::common::products::pad;
use crate::session::Session;
use crate::sketch::{ConstraintKind, Ref, SketchEntity, Tolerance};
use crate::workspace::Workspace;
use glam::DVec2;
use std::f64::consts::PI;

/// A shaft of 20 with +0.3 / +0.1, 10 long.
fn shaft(ws: &mut Workspace) {
    let draw = |s: &mut Session| {
        let id = s.cx.active_sketch.unwrap();
        let sk = s.cx.doc.sketch_mut(id).unwrap();
        let circle = sk.add(SketchEntity::Circle {
            center: DVec2::ZERO,
            radius: 10.0,
        });
        let size = sk.constrain(ConstraintKind::Diameter {
            circle: Ref::curve(circle),
            value: 20.0,
        });
        let c = sk.constraints.iter_mut().find(|c| c.id == size).unwrap();
        c.tolerance = Some(Tolerance {
            upper: 0.3,
            lower: 0.1,
        });
    };
    pad(ws, false, draw, 10.0);
}

/// The diameter the solid has.
fn diameter(s: &Session) -> f64 {
    let solid = &s.cx.build.shapes[0].solid;
    let volume = crate::measure::solid_properties(solid).unwrap().volume;
    2.0 * (volume / (10.0 * PI)).sqrt()
}

fn near(got: f64, known: f64) {
    assert!((got - known).abs() < 1e-6, "{got}, not {known}");
}

#[test]
fn a_shaft_is_copied_at_the_middle_of_its_limits() {
    let mut ws = Workspace::new();
    shaft(&mut ws);
    let typed = ws.active_document().unwrap();
    let before = ws.cx.doc.state.clone();

    assert!(ws.run("middle_sizes"));
    let rows = ws.list_rows("f_mid_sizes");
    assert_eq!(rows.len(), 1);
    let text = rows[0].text.clone().unwrap();
    assert!(text.ends_with("20.2 mm"), "{text}");
    ws.ok();
    assert_eq!(ws.error, None);
    ws.take_file_request();

    // The copy is in front, with the same limits: 20.1 to 20.3.
    let copy = ws.active_document().unwrap();
    assert_ne!(copy, typed);
    near(diameter(&ws), 20.2);
    let sizes = crate::middle_sizes::toleranced(&ws.cx.doc);
    near(sizes[0].upper, 0.1);
    near(sizes[0].lower, -0.1);

    // Back in the part nothing has changed.
    assert!(ws.activate_document(typed));
    near(diameter(&ws), 20.0);
    assert_eq!(ws.cx.doc.state, before);
}

#[test]
fn a_size_with_a_formula_stays_and_is_named() {
    let mut ws = Workspace::new();
    shaft(&mut ws);
    let size = crate::middle_sizes::toleranced(&ws.cx.doc)[0]
        .parameter
        .clone();
    ws.cx.doc.set_formula(&size, "4 * 5mm").unwrap();
    assert!(ws.run("middle_sizes"));
    assert_eq!(ws.list_rows("f_mid_stay").len(), 1);
}

#[test]
fn a_part_without_tolerances_is_told() {
    let mut ws = Workspace::new();
    assert!(ws.run("middle_sizes"));
    ws.ok();
    assert_eq!(ws.error, Some("err_middle_none"));
}
