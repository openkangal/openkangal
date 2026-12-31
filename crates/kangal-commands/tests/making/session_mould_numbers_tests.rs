// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mould Numbers (docs/design/mould-details.md) in the session: the answers of
//! the three sums as they stand in the window.

use crate::command::FieldValue;
use crate::parts::*;
use crate::session::Session;

fn number(s: &mut Session, key: &str, v: f64) {
    s.set_field(key, FieldValue::Number(v));
}

#[track_caller]
fn reads(s: &Session, key: &str, want: f64, within: f64) {
    let FieldValue::Reading { value, .. } = row(s, key) else {
        panic!("{key} is no reading")
    };
    assert!((value - want).abs() < within, "{key}: {value} {want}");
}

#[test]
fn the_numbers_of_a_mould() {
    let mut s = Session::new();
    run(&mut s, "make_mould_numbers");
    // What must be typed is asked for.
    assert!(note(&s, "f_mn_state").is_some());
    length(&mut s, "f_mn_hole", 10.0);
    length(&mut s, "f_mn_pitch", 30.0);
    length(&mut s, "f_mn_depth", 20.0);
    number(&mut s, "f_mn_heat", 0.05);
    number(&mut s, "f_mn_conductivity", 0.035);
    reads(&s, "f_mn_mean", 26.388, 6e-4);
    reads(&s, "f_mn_uneven", 0.6407, 6e-5);
    assert!(!has_row(&s, "f_mn_water"));
    length(&mut s, "f_mn_depth", 12.0);
    assert!(!has_row(&s, "f_mn_mean"));
    assert!(note(&s, "f_mn_state").is_some());

    choose(&mut s, "f_mn_kind", "mn_ejection");
    number(&mut s, "f_mn_shrink", 0.6);
    number(&mut s, "f_mn_plastic", 1500.0);
    number(&mut s, "f_mn_friction", 0.3);
    reads(&s, "f_mn_pressure", 0.9, 1e-9);
    reads(&s, "f_mn_force", 1278.008, 1e-3);
    reads(&s, "f_mn_under", 16.272, 1e-3);
    length(&mut s, "f_mn_free", 200.0);
    reads(&s, "f_mn_bears", 1589.677 / 3.0, 1e-2);
    angle(&mut s, "f_mn_draft", 17.0);
    reads(&s, "f_mn_force", 0.0, 1e-12);
    assert!(note(&s, "f_mn_state").is_some());

    choose(&mut s, "f_mn_kind", "mn_runner");
    number(&mut s, "f_mn_thickness", 0.01);
    number(&mut s, "f_mn_power", 0.35);
    let radii = s.field_text("f_mn_radii");
    let radii: Vec<f64> = radii.split("; ").map(|r| r.parse().unwrap()).collect();
    for (r, want) in radii.iter().zip([1.3120, 1.5884, 2.0]) {
        assert!((r - want).abs() < 1e-2, "{r} {want}");
    }
    assert_eq!(radii.len(), 3);
    ok(&mut s, "numbers");
    assert_eq!(feature_count(&s), feature_count(&Session::new()));
}
