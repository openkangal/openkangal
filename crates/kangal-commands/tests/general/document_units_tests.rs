// SPDX-License-Identifier: AGPL-3.0-or-later
//! Units a document keeps in its file (docs/design/document-units.md).

use crate::command::FieldValue;
use crate::common::plates::{field, id_of, pad_of};
use crate::common::products::new_in;
use crate::doc::Document;
use crate::params::ParamRef;
use crate::session::Session;
use crate::units::{Quantity, UnitSystem};
use crate::workspace::Workspace;

const INCH: Option<UnitSystem> = Some(UnitSystem::Inch);

/// The length of the pad as its dialog shows it.
fn shown(s: &mut Session, pad: &str) -> String {
    let id = id_of(s, pad);
    s.activate(id);
    let text = s.value_text(&field(s, "f_length")).unwrap();
    s.cancel();
    text
}

#[test]
fn a_document_shows_its_own_units() {
    let mut s = Session::new();
    pad_of(&mut s, 50.8, 25.4, 25.4, None);
    let person = s.options().clone();
    assert_eq!(shown(&mut s, "Pad.1"), "25.4");
    assert!(s.choose_units(INCH));
    assert_eq!(shown(&mut s, "Pad.1"), "1");
    assert_eq!(s.number_format().suffix(Quantity::Length), " in");
    // The person's own setting is as it was; the numbers too.
    let id = id_of(&s, "Pad.1");
    s.activate(id);
    assert_eq!(field(&s, "f_length"), FieldValue::Length(25.4));
    // What is typed is in inches.
    s.set_field_formula("f_length", "2").unwrap();
    s.ok();
    assert_eq!(s.error, None);
    s.activate(id);
    assert_eq!(field(&s, "f_length"), FieldValue::Length(50.8));
    s.cancel();
    // Kept in the file, and only there.
    let text = s.cx.doc.to_json();
    let back = Document::from_json(&text).unwrap();
    assert_eq!(back.units(), INCH);
    let mut other = Session::new();
    other.set_options(person);
    assert_eq!(other.number_format().suffix(Quantity::Length), " mm");
    other.load(back);
    assert_eq!(other.number_format().suffix(Quantity::Length), " in");
    // Undone, and taken away again.
    assert!(s.choose_units(None));
    assert_eq!(s.number_format().suffix(Quantity::Length), " mm");
    assert!(!s.cx.doc.to_json().contains("\"units\""));
    assert!(s.run("undo"));
    assert_eq!(s.number_format().suffix(Quantity::Length), " in");
}

#[test]
fn a_formula_without_a_unit_stays_in_mm() {
    let mut s = Session::new();
    pad_of(&mut s, 40.0, 20.0, 10.0, None);
    assert!(s.choose_units(INCH));
    let id = id_of(&s, "Pad.1");
    let path = "FirstLimit\\Length".to_owned();
    let target = ParamRef::Feature { feature: id, path };
    s.set_formula(&target, "10 + 5").unwrap();
    assert_eq!(s.cx.doc.param_value(&target).unwrap().0, 15.0);
    s.set_formula(&target, "1in + 5").unwrap();
    assert!((s.cx.doc.param_value(&target).unwrap().0 - 30.4).abs() < 1e-9);
}

#[test]
fn the_window_follows_the_document_in_front() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let inch = ws.active_document().unwrap();
    pad_of(&mut ws, 50.8, 25.4, 25.4, None);
    assert!(ws.choose_units(INCH));
    assert!(ws.run("new"));
    let mm = ws.active_document().unwrap();
    let unit = |ws: &Workspace| ws.number_format().suffix(Quantity::Length);
    assert_eq!(unit(&ws), " mm");
    assert!(ws.activate_document(inch));
    assert_eq!(unit(&ws), " in");
    assert!(ws.activate_document(mm));
    assert_eq!(unit(&ws), " mm");
    // A drawing begins with the units of what is drawn.
    assert!(ws.activate_document(inch));
    assert!(ws.run("new_drawing"));
    ws.ok();
    assert_eq!(ws.cx.doc.units(), INCH);
}

#[test]
fn a_part_in_inches_keeps_its_size_in_a_product_in_mm() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    new_in(&mut ws, "asm_new_part");
    assert_eq!(ws.take_file_request(), None);
    let part = ws.components(top)[0].document.unwrap();
    assert!(ws.activate_document(part));
    pad_of(&mut ws, 50.8, 25.4, 25.4, None);
    assert!(ws.choose_units(INCH));
    assert!(ws.activate_document(top));
    assert_eq!(ws.number_format().suffix(Quantity::Length), " mm");
    ws.sync_products();
    let (lo, hi) = ws.cx.build.shapes[0].extents().unwrap();
    let size = hi - lo;
    assert!((size.x - 50.8).abs() < 1e-6 && (size.z - 25.4).abs() < 1e-6);
}
