// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stages (docs/design/bladed-wheel.md, "Stages on one shaft"), driven
//! through the session: a pump with three wheels, a fan with its vanes, a
//! turbocharger.

use crate::command::FieldValue;
use crate::common::plates::field;
use crate::doc::FeatureKind;
use crate::session::Session;

/// The dialog with the kind at `at` of its list.
fn started(at: usize) -> Session {
    let mut s = Session::new();
    assert!(s.run("stages"));
    let FieldValue::Choice { options, .. } = field(&s, "f_es_kind") else {
        panic!("no list")
    };
    let selected = at;
    s.set_field("f_es_kind", FieldValue::Choice { options, selected });
    assert!(s.preview.is_some());
    s
}

fn read(s: &Session, key: &str) -> f64 {
    match field(s, key) {
        FieldValue::Reading { value, .. } => value,
        other => panic!("{key}: {other:?}"),
    }
}

/// Lowest and highest z of every body.
fn accepted(s: &mut Session) -> Vec<[f64; 2]> {
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let shapes = s.cx.build.shapes.iter();
    let ends = shapes.map(|b| {
        assert_eq!(kangal_kernel::check_solid(&b.solid), Ok(()));
        let (lo, hi) = b.mesh.bounds().unwrap();
        [lo.z, hi.z]
    });
    ends.collect()
}

#[test]
fn a_pump_with_three_wheels() {
    let mut s = started(0);
    let head = read(&s, "f_es_stage_head");
    assert!((head - 40.0).abs() < 1e-9, "{head}");
    let ends = accepted(&mut s);
    println!("{ends:?}");
    assert_eq!(ends.len(), 3);
    // Equal wheels, the room between them.
    for pair in ends.windows(2) {
        assert!((pair[0][0] - pair[1][1] - 45.0).abs() < 1e-3);
    }
    // The further wheels follow the first.
    let first = s.cx.doc.state.features.iter().find_map(|f| match &f.kind {
        FeatureKind::BladedWheel(w) if w.of.is_none() => Some(f.id),
        _ => None,
    });
    s.activate(first.unwrap());
    s.set_field("f_bw_boss", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let tall = |s: &Session| -> Vec<f64> {
        let ends = s.cx.build.shapes.iter().map(|b| b.mesh.bounds().unwrap());
        ends.map(|(lo, hi)| hi.z - lo.z).collect()
    };
    let now = tall(&s);
    println!("{now:?}");
    assert!((now[0] - now[2]).abs() < 1e-3 && now[0] > ends[0][1] - ends[0][0]);
}

#[test]
fn a_fan_with_vanes_behind_it() {
    let mut s = started(1);
    let ends = accepted(&mut s);
    println!("{ends:?}");
    assert_eq!(ends.len(), 2);
    assert!(ends[1][1] < ends[0][0]);
}

#[test]
fn a_turbocharger_has_its_wheels_back_to_back() {
    let mut s = started(2);
    let ends = accepted(&mut s);
    println!("{ends:?}");
    assert_eq!(ends.len(), 2);
    assert!(ends[0][0].abs() < 1e-6 && ends[0][1] > 0.0);
    assert!((ends[1][1] + 45.0).abs() < 1e-6 && ends[1][0] < -45.0);
}

#[test]
fn nothing_ticked_makes_nothing() {
    let mut s = started(0);
    s.set_field("f_es_make_wheels", FieldValue::Bool(false));
    s.ok();
    assert_eq!(s.error, Some("err_es_none"));
}
