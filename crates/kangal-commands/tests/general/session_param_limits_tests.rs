// SPDX-License-Identifier: AGPL-3.0-or-later
//! Limits, allowed values, comments and order of the user parameters
//! (docs/design/general-options.md, "Parameters") through the Formula
//! dialog.

use crate::command::{split_more, FieldValue};
use crate::common::plates::{field, id_of, pad_of};
use crate::params::{ParamKind, ParamRef};
use crate::session::Session;

fn value(s: &Session, r: &ParamRef) -> f64 {
    s.cx.doc.param_value(r).unwrap().0
}

fn list(s: &Session, key: &str) -> (usize, Option<usize>) {
    match field(s, key) {
        FieldValue::List { rows, selected } => (rows, selected),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_bracket_width_from_a_list_of_sizes() {
    let mut s = Session::new();
    pad_of(&mut s, 60.0, 30.0, 8.0, None);
    let pad = id_of(&s, "Pad.1");
    let t = s.add_parameter(ParamKind::Length, Some("T"), Some("8 mm"));
    let w = s.add_parameter(ParamKind::Length, Some("W"), Some("60 mm"));
    let (t, w) = (ParamRef::User(t.unwrap()), ParamRef::User(w.unwrap()));
    let height = ParamRef::feature(pad, "FirstLimit\\Length");
    s.set_formula(&height, "T").unwrap();

    assert!(s.edit_parameter(&t));
    let rows = s.dialog().unwrap();
    assert!(split_more(&rows).1.iter().any(|f| f.key == "f_fx_values"));
    assert!(rows.iter().all(|f| f.key != "f_fx_choice"));
    s.set_field_text("f_fx_values", "5; 6; 10");
    // 8 is not on the list: the nearest is 6 or 10, not a refusal.
    assert!(rows.iter().all(|f| f.key != "f_fx_message"));
    assert_eq!(list(&s, "f_fx_choice").0, 3);
    let now = value(&s, &t);
    assert!([6.0, 10.0].contains(&now), "{now}");
    // One chosen in the list drives the pad.
    s.set_field(
        "f_fx_choice",
        FieldValue::List {
            rows: 3,
            selected: Some(0),
        },
    );
    assert_eq!(value(&s, &t), 5.0);
    assert_eq!(value(&s, &height), 5.0);
    assert_eq!(list(&s, "f_fx_choice").1, Some(0));
    // A value beside the list is refused in words.
    s.set_field("f_fx_value", FieldValue::Length(7.0));
    assert_eq!(value(&s, &t), 5.0);
    assert!(s.dialog().unwrap().iter().any(|f| f.key == "f_fx_message"));
    s.set_field_text("f_fx_comment", "Plate thickness in stock");
    // W above T.
    assert!(s.edit_parameter(&w));
    s.press("f_fx_up");
    let user = &s.cx.doc.state.parameters.user;
    assert_eq!((user[0].name.as_str(), user[1].name.as_str()), ("W", "T"));
    assert_eq!(user[1].comment, "Plate thickness in stock");
    // The formula of the pad at rest: the value stays.
    assert!(s.edit_parameter(&height));
    s.set_field("f_fx_active", FieldValue::Bool(false));
    s.set_parameter_value(&t, 10.0).unwrap();
    assert_eq!(value(&s, &height), 5.0);
    s.set_field("f_fx_active", FieldValue::Bool(true));
    assert_eq!(value(&s, &height), 10.0);
}
