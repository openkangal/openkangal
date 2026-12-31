// SPDX-License-Identifier: AGPL-3.0-or-later
//! Volute (docs/design/volute.md), driven through the session like a user:
//! the housing of a pump, a volute that follows its wheel, a fan housing
//! typed without one, and the refusals in words.

use crate::command::FieldValue;
use crate::common::plates::field;
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use crate::volute::{definition, Volute};

/// Another entry of the list `key`.
fn choose(s: &mut Session, key: &str, at: usize) {
    let FieldValue::Choice { options, .. } = field(s, key) else {
        panic!("{key} is no list")
    };
    s.set_field(
        key,
        FieldValue::Choice {
            options,
            selected: at,
        },
    );
}

fn accepted(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    s.cx.doc.state.features.last().unwrap().id
}

fn data(s: &Session, id: FeatureId) -> &Volute {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Volute(x) => x,
        k => panic!("no volute: {k:?}"),
    }
}

fn volumes(s: &Session) -> Vec<f64> {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let shapes = &s.cx.build.shapes;
    let volume = |b: &crate::build::Shape| {
        assert_eq!(kangal_kernel::check_solid(&b.solid), Ok(()));
        crate::measure::solid_properties(&b.solid).unwrap().volume
    };
    shapes.iter().map(volume).collect()
}

/// A pump wheel sized for its usual duty, and an empty body in work.
fn pump() -> (Session, FeatureId) {
    let mut s = Session::new();
    assert!(s.run("bladed_wheel"));
    // The last but one of the kinds.
    choose(&mut s, "f_bw_kind", 5);
    s.press("f_bw_size");
    let wheel = accepted(&mut s);
    assert!(s.run("insert_body"));
    if s.active_id().is_some() {
        s.ok();
    }
    (s, wheel)
}

#[test]
fn a_pump_gets_its_housing() {
    let (mut s, wheel) = pump();
    assert!(s.run("volute"));
    s.click(wheel, false);
    assert_eq!(s.error, None);
    // What the wheel gives is read, not typed.
    let FieldValue::Reading { value: inlet, .. } = field(&s, "f_vo_inlet") else {
        panic!("the inlet is still typed")
    };
    assert!(matches!(
        field(&s, "f_vo_angle"),
        FieldValue::Reading { .. }
    ));
    assert!(s.preview.is_some());
    let id = accepted(&mut s);
    let v = volumes(&s);
    println!("inlet {inlet} mm, volumes {v:?}");
    assert_eq!(v.len(), 2);
    let made = definition(&s.cx.doc, data(&s, id), Some(id)).unwrap().spec;
    assert!((made.inlet - inlet).abs() < 1e-3 * inlet);

    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(data(&t, id), data(&s, id));
    assert_eq!(volumes(&t), v);
}

#[test]
fn a_volute_follows_its_wheel() {
    let (mut s, wheel) = pump();
    assert!(s.run("volute"));
    s.click(wheel, false);
    choose(&mut s, "f_vo_result", 1);
    let id = accepted(&mut s);
    let before = volumes(&s)[1];
    s.activate(wheel);
    let FieldValue::Length(width) = field(&s, "f_bw_width") else {
        panic!("no width")
    };
    s.set_field("f_bw_width", FieldValue::Length(1.2 * width));
    s.ok();
    assert_eq!(s.error, None);
    let after = volumes(&s)[1];
    println!("{before:.0} mm3 around {width:.1} mm, then {after:.0}");
    assert!(after > 1.05 * before);
    let spec = definition(&s.cx.doc, data(&s, id), Some(id)).unwrap().spec;
    assert!((spec.width - 1.2 * width).abs() < 1e-9);
}

/// A fan housing with parallel sides, typed.
#[test]
fn a_fan_housing_is_typed_without_a_wheel() {
    let mut s = Session::new();
    assert!(s.run("volute"));
    choose(&mut s, "f_vo_shape", 1);
    choose(&mut s, "f_vo_growth", 1);
    for (key, v) in [
        ("f_vo_inlet", 300.0),
        ("f_vo_width", 110.0),
        ("f_vo_floor", 0.0),
        ("f_vo_wall", 2.0),
    ] {
        s.set_field(key, FieldValue::Length(v));
    }
    s.set_field("f_vo_flank", FieldValue::Angle(0.0));
    s.set_field("f_vo_angle", FieldValue::Angle(72f64.to_radians()));
    s.press("f_vo_size");
    // No outlet at all is refused in words, and the dialog stays open.
    s.set_field("f_vo_outlet_length", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_vo_outlet"));
    s.press("f_vo_size");
    accepted(&mut s);
    println!("fan housing {:?}", volumes(&s));
}

#[test]
fn an_axial_wheel_has_no_volute() {
    let mut s = Session::new();
    assert!(s.run("bladed_wheel"));
    choose(&mut s, "f_bw_kind", 4);
    let fan = accepted(&mut s);
    assert!(s.run("volute"));
    s.click(fan, false);
    let FieldValue::Slot { filled, .. } = field(&s, "f_vo_of") else {
        panic!("no box")
    };
    assert!(filled.is_none());
}
