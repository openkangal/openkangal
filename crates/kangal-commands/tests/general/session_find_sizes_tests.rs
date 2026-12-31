// SPDX-License-Identifier: AGPL-3.0-or-later
//! Find Sizes (docs/design/find-sizes.md) through its window.

use crate::command::FieldValue;
use crate::common::plates::{field, id_of, pad_of, v};
use crate::params::fields::dimension_path;
use crate::params::{ParamKind, ParamRef};
use crate::session::Session;
use crate::sketch::ConstraintKind;

fn value(s: &Session, r: &ParamRef) -> f64 {
    s.cx.doc.param_value(r).unwrap().0
}

/// Clicks the parameter in the list and sets its limits.
fn search_between(s: &mut Session, size: &ParamRef, from: f64, to: f64) {
    let name = s.cx.doc.param_label(size);
    let texts: Vec<String> = (s.list_rows("f_know_params").iter())
        .map(|r| s.list_row_text(r))
        .collect();
    let at = texts.iter().position(|t| t.starts_with(&name));
    let selected = Some(at.unwrap_or_else(|| panic!("{name} in {texts:?}")));
    let rows = texts.len();
    s.set_field("f_know_params", FieldValue::List { rows, selected });
    s.set_field("f_size_from", FieldValue::Length(from));
    s.set_field("f_size_to", FieldValue::Length(to));
}

fn is_offered(s: &Session, key: &str) -> bool {
    s.dialog().unwrap().iter().any(|f| f.key == key)
}

/// A cylinder of 60 across and 90 high, both of them dimensions.
fn can() -> (Session, ParamRef, ParamRef) {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.run("circle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(30.0, 0.0), 0.0);
    let sketch = s.cx.active_sketch.unwrap();
    let circle = s.cx.doc.sketch(sketch).unwrap().elements.last().unwrap().id;
    assert!(s.run("constraint"));
    s.click_element(circle, false);
    s.point(v(40.0, 40.0), 0.0);
    let last = s.cx.doc.sketch(sketch).unwrap().constraints.last().unwrap();
    assert!(matches!(last.kind, ConstraintKind::Diameter { .. }));
    let across = ParamRef::feature(sketch, dimension_path(last.id));
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(90.0));
    s.ok();
    assert_eq!(s.error, None);
    let high = ParamRef::feature(id_of(&s, "Pad.1"), "FirstLimit\\Length");
    (s, across, high)
}

/// The least surface of a closed can of one litre: V = pi r² h and
/// dA/dr = 0 give h = 2 r = (4 V / pi)^(1/3) = 108.385 mm.
#[test]
fn a_can_of_a_wished_volume_is_as_high_as_it_is_wide() {
    let (mut s, across, high) = can();
    let before = s.cx.doc.to_json_at(None);
    let depth = s.cx.doc.undo_depth();
    assert!(s.run("know_sizes"));
    s.press("f_size_search");
    assert_eq!(s.error, Some("err_size_none"));
    search_between(&mut s, &across, 20.0, 200.0);
    search_between(&mut s, &high, 20.0, 400.0);
    let least = FieldValue::Choice {
        options: &[],
        selected: 1,
    };
    s.set_field("f_size_least", least);
    s.set_field("f_size_holds", FieldValue::Bool(true));
    s.set_field("f_size_volume", FieldValue::Number(1.0e6));
    s.press("f_size_search");
    assert_eq!(s.error, None);
    assert!(
        is_offered(&s, "f_size_use"),
        "{}",
        s.field_text("f_size_message")
    );
    assert_eq!(s.cx.doc.to_json_at(None), before, "only looked for");
    s.press("f_size_use");
    assert_eq!(s.error, None);
    let side = (4.0e6 / std::f64::consts::PI).cbrt();
    for size in [&across, &high] {
        assert!((value(&s, size) - side).abs() < 0.02, "{}", value(&s, size));
    }
    assert_eq!(s.cx.doc.undo_depth(), depth + 1);
}

/// 60 x 30 mm at the foot: 27 000 mm³ are 15 mm high; and 1 000 000 mm³
/// cannot be reached below 50 mm.
#[test]
fn a_height_is_found_for_a_volume() {
    let mut s = Session::new();
    pad_of(&mut s, 60.0, 30.0, 8.0, None);
    let high = ParamRef::feature(id_of(&s, "Pad.1"), "FirstLimit\\Length");
    assert!(s.run("know_sizes"));
    search_between(&mut s, &high, 1.0, 50.0);
    s.set_field("f_size_holds", FieldValue::Bool(true));
    // At first the volume it has.
    let volume = field(&s, "f_size_volume");
    assert!(
        matches!(volume, FieldValue::Number(v) if (v - 14_400.0).abs() < 1.0e-6),
        "{volume:?}"
    );
    s.set_field("f_size_volume", FieldValue::Number(1.0e6));
    s.press("f_size_search");
    assert!(!is_offered(&s, "f_size_use"));
    assert!(s.field_text("f_size_message").contains("volume"));
    s.set_field("f_size_volume", FieldValue::Number(27_000.0));
    s.press("f_size_search");
    s.press("f_size_use");
    assert!((value(&s, &high) - 15.0).abs() < 1.0e-5);
}

/// The least mass is at the smallest height, unless a check of the part
/// wants more.
#[test]
fn a_check_of_the_part_limits_the_search() {
    let mut s = Session::new();
    pad_of(&mut s, 60.0, 30.0, 20.0, None);
    let pad = ParamRef::feature(id_of(&s, "Pad.1"), "FirstLimit\\Length");
    let high = s.add_parameter(ParamKind::Length, Some("Height"), Some("20 mm"));
    let high = ParamRef::User(high.unwrap());
    s.set_formula(&pad, "Height").unwrap();
    let found = |s: &mut Session| {
        assert!(s.run("know_sizes"));
        search_between(s, &high, 5.0, 50.0);
        s.press("f_size_search");
        s.press("f_size_use");
        assert_eq!(s.error, None);
        s.ok();
        // The pad follows the parameter that was searched.
        assert_eq!(value(s, &pad), value(s, &high));
        value(s, &high)
    };
    assert_eq!(found(&mut s), 5.0);
    s.cx.doc.set_param_value(&high, 20.0).unwrap();
    assert!(s.run("know_check"));
    s.set_field_text("f_check_condition", "Height >= 12mm");
    s.ok();
    assert_eq!(s.error, None);
    let found = found(&mut s);
    assert!((12.0..12.002).contains(&found), "{found}");
}
