// SPDX-License-Identifier: AGPL-3.0-or-later
//! The decimal sign of the person (docs/design/parameters.md §6).

use crate::command::{Cell, FieldValue};
use crate::session::document_units::COMMAND;
use crate::session::Session;
use crate::units::settings::{SIGN, SIGNS};
use crate::units::Quantity;

fn sign_of(s: &Session) -> usize {
    match s.dialog_row(SIGN.key).map(|f| f.value) {
        Some(FieldValue::Choice { selected, .. }) => selected,
        other => panic!("{other:?}"),
    }
}

fn choose(s: &mut Session, selected: usize) {
    let options = SIGNS;
    s.set_field(SIGN.key, FieldValue::Choice { options, selected });
}

fn shown(s: &Session) -> String {
    s.number_format().text(Quantity::Real, 1234.5)
}

#[test]
fn the_sign_is_chosen_beside_the_units_and_is_the_persons_own() {
    let mut s = Session::new();
    assert_eq!(shown(&s), "1234.5");
    let before = s.cx.doc.to_json();
    assert!(s.run(COMMAND));
    assert_eq!(sign_of(&s), 0);
    choose(&mut s, 1);
    s.cancel();
    assert_eq!(shown(&s), "1234.5");
    assert!(s.run(COMMAND));
    choose(&mut s, 1);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(shown(&s), "1234,5");
    // The front end stores it; the document knows nothing of it.
    assert!(s.take_options_change().is_some());
    assert_eq!(s.cx.doc.to_json(), before);
    s.choose_decimal_sign(0);
    assert_eq!(shown(&s), "1234.5");
}

#[test]
fn sentences_are_turned_where_they_are_shown() {
    let mut s = Session::new();
    let note = "Pressure.1: 27.35 MPa";
    assert_eq!(s.said(note), note);
    s.choose_decimal_sign(1);
    assert_eq!(s.said(note), "Pressure.1: 27,35 MPa");
    // A cell to type into: a number is turned, a name is not.
    let cell = |text: &str| Cell::typed(text, true);
    assert_eq!(s.cell_text("", (0, 1), &cell("0.125")), "0,125");
    assert_eq!(s.cell_text("", (0, 0), &cell("0.125")), "0.125");
    assert_eq!(s.cell_text("", (0, 1), &cell("size 0.5 mm")), "size 0.5 mm");
}

/// What a cell holds after `typed` with the sign `sign`.
fn typed(sign: usize, typed: &str) -> String {
    let mut s = Session::new();
    s.choose_decimal_sign(sign);
    assert!(s.run("material_from_test"));
    s.set_field_text("f_mt_points", "0,0\n0.1,100\n");
    s.set_field_text("f_mt_points[#1, #1]", typed);
    assert_eq!(s.error, None, "{typed}");
    let sheet = s.sheet("f_mt_points");
    sheet.rows[1].cells[1].text.clone()
}

#[test]
fn a_cell_reads_a_number_like_any_row() {
    for (sign, text, held) in [
        (0, "1,234", "1234"),
        (1, "1,234", "1.234"),
        (0, "1.234,5", "1234.5"),
        (1, "1.234,5", "1234.5"),
        (0, "12,5", "12.5"),
        (1, "12.5", "12.5"),
    ] {
        assert_eq!(typed(sign, text), held, "{text}");
    }
}

/// A table from a file is the same whoever reads it.
#[test]
fn a_pasted_table_does_not_follow_the_sign() {
    let read = |sign| {
        let mut s = Session::new();
        s.choose_decimal_sign(sign);
        assert!(s.run("material_from_test"));
        s.set_field_text("f_mt_points", "0\t0\n0,125\t1,234\n");
        assert_eq!(s.error, None);
        s.sheet("f_mt_points")
    };
    assert_eq!(read(0), read(1));
}
