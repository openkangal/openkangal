// SPDX-License-Identifier: AGPL-3.0-or-later
//! Equivalent Dimensions, the Knowledge Inspector, Locked and the name of a
//! formula (docs/design/parameters.md §7) through their windows.

use crate::command::FieldValue;
use crate::common::plates::{field, id_of, pad_of};
use crate::params::{ParamKind, ParamRef};
use crate::session::Session;

fn value(s: &Session, r: &ParamRef) -> f64 {
    s.cx.doc.param_value(r).unwrap().0
}

/// Clicks the row of list `key` whose text starts with `name`.
fn choose(s: &mut Session, key: &str, name: &str) {
    let texts: Vec<String> = (s.list_rows(key).iter())
        .map(|r| s.list_row_text(r))
        .collect();
    let at = texts.iter().position(|t| t.starts_with(name));
    let at = at.unwrap_or_else(|| panic!("{name} in {texts:?}"));
    let rows = texts.len();
    s.set_field(
        key,
        FieldValue::List {
            rows,
            selected: Some(at),
        },
    );
}

#[test]
fn two_pads_stay_as_high_as_each_other() {
    let mut s = Session::new();
    pad_of(&mut s, 60.0, 30.0, 8.0, None);
    pad_of(&mut s, 20.0, 10.0, 25.0, None);
    let height = |s: &Session, pad| ParamRef::feature(id_of(s, pad), "FirstLimit\\Length");
    let (a, b) = (height(&s, "Pad.1"), height(&s, "Pad.2"));
    let depth = s.cx.doc.undo_depth();
    assert!(s.run("know_equal"));
    s.ok();
    assert_eq!(s.error, Some("err_equal_two"));
    for r in [&a, &b] {
        let name = s.cx.doc.param_label(r);
        choose(&mut s, "f_know_params", &name);
    }
    assert_eq!(field(&s, "f_equal_value"), FieldValue::Length(8.0));
    s.set_field("f_equal_value", FieldValue::Length(12.0));
    s.set_field_text("f_equal_name", "Height");
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!((value(&s, &a), value(&s, &b)), (12.0, 12.0));
    assert_eq!(s.cx.doc.undo_depth(), depth + 1);
    let one = s.cx.doc.resolve_param("Height").unwrap();
    s.cx.doc.set_param_value(&one, 15.0).unwrap();
    assert_eq!((value(&s, &a), value(&s, &b)), (15.0, 15.0));
}

#[test]
fn another_width_is_tried_before_it_is_used() {
    let mut s = Session::new();
    pad_of(&mut s, 60.0, 30.0, 8.0, None);
    let w = s.add_parameter(ParamKind::Length, Some("Wall"), Some("4 mm"));
    let w = ParamRef::User(w.unwrap());
    let height = ParamRef::feature(id_of(&s, "Pad.1"), "FirstLimit\\Length");
    s.cx.doc.set_formula(&height, "Wall * 2").unwrap();
    let before = s.cx.doc.to_json_at(None);
    assert!(s.run("know_inspector"));
    choose(&mut s, "f_know_params", "Wall");
    assert_eq!(s.list_rows("f_insp_followers").len(), 1);
    assert!(s.list_rows("f_insp_sources").is_empty());
    s.set_field("f_insp_try", FieldValue::Length(5.0));
    assert_eq!(s.list_rows("f_insp_changes").len(), 2);
    assert_eq!(s.cx.doc.to_json_at(None), before);
    s.press("f_insp_use");
    assert_eq!((value(&s, &w), value(&s, &height)), (5.0, 10.0));
    // On to what follows it: a formula sets that one, no value is tried.
    choose(&mut s, "f_insp_followers", "");
    assert!(s.dialog().unwrap().iter().all(|f| f.key != "f_insp_try"));
    assert_eq!(s.list_rows("f_insp_sources").len(), 1);
}

#[test]
fn a_locked_parameter_and_a_named_formula() {
    let mut s = Session::new();
    let w = s.add_parameter(ParamKind::Length, Some("W"), Some("40 mm"));
    let h = s.add_parameter(ParamKind::Length, Some("H"), Some("1 mm"));
    let (w, h) = (ParamRef::User(w.unwrap()), ParamRef::User(h.unwrap()));
    s.cx.doc.set_formula(&h, "W / 2").unwrap();
    assert!(s.edit_parameter(&w));
    s.set_field("f_fx_locked", FieldValue::Bool(true));
    s.set_field("f_fx_value", FieldValue::Length(50.0));
    assert_eq!(value(&s, &w), 40.0);
    s.set_field("f_fx_locked", FieldValue::Bool(false));
    s.set_field("f_fx_value", FieldValue::Length(50.0));
    assert_eq!((value(&s, &w), value(&s, &h)), (50.0, 25.0));
    s.cancel();
    assert!(s.edit_parameter(&h));
    s.set_field_text("f_fx_relation", "HalfWidth");
    assert_eq!(s.cx.doc.state.parameters.relations[0].name, "HalfWidth");
}
