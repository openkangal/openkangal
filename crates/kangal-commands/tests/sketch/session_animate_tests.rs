// SPDX-License-Identifier: AGPL-3.0-or-later
//! Animate Constraint on a crank with a connecting rod.

use super::modify_tests::{elements, line, sketch, sketcher, v};
use crate::command::{FieldValue, Unit};
use crate::session::Session;
use crate::sketch::{ConstraintId, ConstraintKind, Ref, SketchEntity};
use glam::DVec2;

/// A crank of 20 mm round the origin and a rod of 60 mm whose far end runs
/// on the H axis; returns the angle of the crank.
fn crank(s: &mut Session) -> ConstraintId {
    let a = v(
        20.0 * 60f64.to_radians().cos(),
        20.0 * 60f64.to_radians().sin(),
    );
    let far = v(a.x + (3600.0 - a.y * a.y).sqrt(), 0.0);
    for (p, q) in [(DVec2::ZERO, a), (a, far)] {
        s.click_empty();
        assert!(s.run("line"));
        s.point(p, 1e-6);
        s.point(q, 1e-6);
        s.cancel();
    }
    let id = s.cx.active_sketch.unwrap();
    let [c, r] = [0, 1].map(|k| elements(s)[k].id);
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for kind in [
        ConstraintKind::Length {
            line: Ref::curve(c),
            value: 20.0,
        },
        ConstraintKind::Length {
            line: Ref::curve(r),
            value: 60.0,
        },
    ] {
        sk.constrain(kind);
    }
    sk.constrain(ConstraintKind::Angle {
        a: Ref::H_AXIS,
        b: Ref::curve(c),
        value: 60f64.to_radians(),
    })
}

#[test]
fn a_crank_runs_through_its_angle_and_the_document_stays() {
    let mut s = sketcher();
    let angle = crank(&mut s);
    // The dimensions put in by hand get their numbers.
    s.refresh();
    let before = s.cx.doc.to_json_at(None);
    s.click_constraint(angle, false);
    assert!(s.run("animate_constraint"));
    assert_eq!(s.error, None);
    s.set_field("f_anim_from", FieldValue::Angle(10f64.to_radians()));
    s.set_field("f_anim_to", FieldValue::Angle(170f64.to_radians()));
    s.set_field(
        "f_anim_value",
        FieldValue::Slider {
            value: 120f64.to_radians(),
            min: 0.0,
            max: 0.0,
            unit: Unit::Angle,
        },
    );
    // The preview is the crank at 120 degrees, its rod still 60 mm.
    let shown = s.rubber();
    let SketchEntity::Line { a, b } = shown[0] else {
        panic!("the crank")
    };
    assert!(((b - a).to_angle().to_degrees() - 120.0).abs() < 1e-6);
    let SketchEntity::Line { a, b } = shown[1] else {
        panic!("the rod")
    };
    assert!((a.distance(b) - 60.0).abs() < 1e-6 && b.y.abs() < 1e-6);
    // Played to the end, back and forth.
    s.press("f_anim_play");
    let value = |s: &Session| match s.dialog().unwrap().iter().find(|f| f.key == "f_anim_value") {
        Some(f) => match f.value {
            FieldValue::Slider { value, .. } => value.to_degrees(),
            _ => panic!("a slider"),
        },
        None => panic!("a value"),
    };
    let mut most = 0.0f64;
    for _ in 0..40 {
        assert!(s.tick(0.1));
        most = most.max(value(&s));
    }
    assert!((most - 170.0).abs() < 1e-6, "{most}");
    assert!(value(&s) < 170.0, "on its way back");
    s.cancel();
    assert_eq!(s.cx.doc.to_json_at(None), before);
    assert!(s.rubber().is_empty());
}

#[test]
fn a_value_the_sketch_cannot_take_stops_it_and_a_kept_one_is_an_undo_step() {
    let mut s = sketcher();
    crank(&mut s);
    // The rod cannot be shorter than what the crank needs to reach the axis.
    let rod = sketch(&s)
        .constraints
        .iter()
        .find(|c| c.kind.value() == Some(60.0))
        .unwrap()
        .id;
    s.click_empty();
    s.click_constraint(rod, false);
    assert!(s.run("animate_constraint"));
    s.set_field("f_anim_from", FieldValue::Length(5.0));
    s.set_field("f_anim_to", FieldValue::Length(80.0));
    let slide = |s: &mut Session, value: f64| {
        s.set_field(
            "f_anim_value",
            FieldValue::Slider {
                value,
                min: 0.0,
                max: 0.0,
                unit: Unit::Length,
            },
        );
    };
    slide(&mut s, 5.0);
    let state = |s: &Session| {
        let rows = s.dialog().unwrap();
        rows.iter()
            .any(|f| f.value == FieldValue::Info("anim_stuck"))
    };
    assert!(state(&s));
    slide(&mut s, 75.0);
    assert!(!state(&s));
    let undo = s.cx.doc.undo_depth();
    s.press("f_anim_keep");
    assert_eq!(s.cx.doc.undo_depth(), undo + 1);
    s.ok();
    let (a, b) = line(&s, elements(&s)[1].id);
    assert!((a.distance(b) - 75.0).abs() < 1e-6);
}
