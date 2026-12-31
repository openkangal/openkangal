// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values that are no lengths, driven like a user does (docs/design/
//! values.md): a family with a pocket that is there or not, a cover that
//! follows a measured height, circles through a measure, and the question
//! before a parameter that others read is deleted.

use crate::command::FieldValue;
use crate::params::expr::FormulaError;
use crate::params::readers::Readers;
use crate::params::{ParamError, ParamKind, ParamRef};
use crate::parts;
use crate::session::Session;
use kangal_core::{DVec2, DVec3};

fn set(s: &mut Session, name: &str, value: &str) {
    let r = s.resolve_param(name).unwrap_or_else(|| panic!("no {name}"));
    s.set_parameter(&r, value).unwrap();
}

fn value(s: &Session, name: &str) -> f64 {
    let r = s.resolve_param(name).unwrap_or_else(|| panic!("no {name}"));
    s.cx.doc.param_value(&r).unwrap().0
}

fn formula(s: &mut Session, name: &str, text: &str) {
    let r = s.resolve_param(name).unwrap_or_else(|| panic!("no {name}"));
    s.set_formula(&r, text).unwrap();
}

fn volume(s: &Session) -> f64 {
    parts::volume(s, parts::id(s, "PartBody"))
}

/// A pad of `size` from `corner` on the xy plane, `high` mm high.
fn block(s: &mut Session, corner: DVec2, size: DVec2, high: f64) {
    parts::sketch_on(s, "xy plane");
    parts::rectangle(s, corner, corner + size);
    let sketch = parts::exit(s);
    parts::pad(s, sketch, high);
}

/// 80 x 50 x 20 with a pocket 30 x 20 x 8 from above, the length by a
/// parameter: the sketch is on the yz plane, the pad goes along x.
fn family() -> Session {
    let mut s = Session::new();
    s.add_parameter(ParamKind::Length, Some("L"), Some("80"))
        .unwrap();
    s.add_parameter(ParamKind::Truth, Some("Cut"), Some("yes"))
        .unwrap();
    parts::sketch_on(&mut s, "yz plane");
    let corners = [DVec3::ZERO, DVec3::new(0.0, 50.0, 20.0)].map(|p| parts::at(&s, p));
    parts::rectangle(&mut s, corners[0], corners[1]);
    let sketch = parts::exit(&mut s);
    parts::pad(&mut s, sketch, 80.0);
    let grows = parts::bbox(parts::solid(&s, parts::id(&s, "PartBody")));
    let x = if grows.1.x > 1.0 { 1.0 } else { -1.0 };
    parts::sketch_on_face(&mut s, DVec3::new(40.0 * x, 25.0, 20.0));
    let corners = [
        DVec3::new(10.0 * x, 10.0, 20.0),
        DVec3::new(40.0 * x, 30.0, 20.0),
    ];
    let corners = corners.map(|p| parts::at(&s, p));
    parts::rectangle(&mut s, corners[0], corners[1]);
    let sketch = parts::exit(&mut s);
    parts::pocket(&mut s, sketch, 8.0);
    formula(&mut s, "Pad.1\\FirstLimit\\Length", "L");
    formula(&mut s, "Pocket.1\\Active", "Cut");
    s
}

#[test]
fn a_table_says_how_long_a_block_is_and_whether_it_has_its_pocket() {
    let mut s = family();
    assert!((volume(&s) - 75_200.0).abs() < 1e-6);
    s.click_empty();
    assert!(s.run("know_design_table"));
    s.set_field_text(
        "f_dt_text",
        "Size;L (mm);Cut\nS;80;no\nM;80;yes\nL;120;yes\n",
    );
    s.ok();
    assert_eq!(s.error, None);
    for (row, expected) in [("1", 80_000.0), ("2", 75_200.0), ("3", 115_200.0)] {
        set(&mut s, "DesignTable.1.Row", row);
        assert!((volume(&s) - expected).abs() < 1e-6, "row {row}");
    }
    // Such a feature is not switched by hand.
    let pocket = parts::id(&s, "Pocket.1");
    s.click_empty();
    s.click(pocket, false);
    s.run("deactivate");
    s.ok();
    assert_eq!(s.error, Some("err_switched"));
    s.cancel();
    // Opened again it is the same.
    let mut t = parts::reopen(&s);
    set(&mut t, "DesignTable.1.Row", "1");
    assert!((volume(&t) - 80_000.0).abs() < 1e-6);
}

/// Pad.1 10.2 high, its height kept as Measure.1, and Pad.2 beside it as high
/// as that less a clearance of 0.2.
fn covered() -> Session {
    let mut s = Session::new();
    s.add_parameter(ParamKind::Length, Some("Clearance"), Some("0.2"))
        .unwrap();
    block(&mut s, DVec2::ZERO, DVec2::new(40.0, 20.0), 10.2);
    s.click_empty();
    parts::run(&mut s, "measure_between");
    let xy = parts::id(&s, "xy plane");
    s.click(xy, false);
    let (body, top) = parts::face_at(&s, DVec3::new(20.0, 10.0, 10.2));
    s.click_sub(body, top, false);
    s.set_field("f_m_keep", FieldValue::Bool(true));
    parts::ok(&mut s, "the measure");
    block(&mut s, DVec2::new(40.0, 0.0), DVec2::new(40.0, 20.0), 5.0);
    formula(
        &mut s,
        "Pad.2\\FirstLimit\\Length",
        "Measure.1\\Distance - Clearance",
    );
    s
}

#[test]
fn a_cover_follows_a_measured_height_in_one_update() {
    let mut s = covered();
    assert!((value(&s, "Pad.2\\FirstLimit\\Length") - 10.0).abs() < 1e-9);
    assert!((volume(&s) - 800.0 * 20.2).abs() < 1e-6);
    set(&mut s, "Pad.1\\FirstLimit\\Length", "12.2");
    assert!((value(&s, "Pad.2\\FirstLimit\\Length") - 12.0).abs() < 1e-9);
    assert!((volume(&s) - 800.0 * 24.2).abs() < 1e-6);
    assert!(s.run("undo"));
    assert!((volume(&s) - 800.0 * 20.2).abs() < 1e-6);
    // The file holds what was read.
    let t = parts::reopen(&s);
    assert!((value(&t, "Measure.1\\Distance") - 10.2).abs() < 1e-9);
    assert!((volume(&t) - 800.0 * 20.2).abs() < 1e-6);
}

#[test]
fn a_circle_through_a_measure_is_refused_with_the_way_round() {
    let mut s = covered();
    let first = s.resolve_param("Pad.1\\FirstLimit\\Length").unwrap();
    let before = s.cx.doc.to_json_at(None);
    let Err(ParamError::Formula(FormulaError::Cycle(way))) =
        s.set_formula(&first, "Pad.2\\FirstLimit\\Length")
    else {
        panic!("a circle");
    };
    assert_eq!(way.len(), 5, "{way:?}");
    let order = ["Pad.1", "Pad.2", "Measure.1", "Measure.1", "Pad.1"];
    for (name, expected) in way.iter().zip(order) {
        assert!(name.contains(expected), "{way:?}");
    }
    assert_eq!(s.cx.doc.to_json_at(None), before);
}

#[test]
fn a_parameter_that_is_read_is_deleted_after_a_question() {
    let mut s = covered();
    let Some(ParamRef::User(id)) = s.resolve_param("Clearance") else {
        panic!("a user parameter");
    };
    assert!(matches!(s.delete_parameter(id), Err(ParamError::Used(..))));
    s.ask_delete_parameter(id).unwrap();
    assert_eq!(s.active_id(), Some("formula"));
    assert_eq!(s.list_rows("f_fx_readers").len(), 1);
    s.press("f_fx_keep");
    assert!(s.resolve_param("Clearance").is_some());
    s.press("f_fx_delete");
    s.press("f_fx_delete_now");
    s.ok();
    assert!(s.resolve_param("Clearance").is_none());
    assert!((value(&s, "Pad.2\\FirstLimit\\Length") - 10.0).abs() < 1e-9);
    assert!(s.run("undo"));
    s.delete_parameter_with(id, Readers::Delete).unwrap();
    let cover = s.resolve_param("Pad.2\\FirstLimit\\Length").unwrap();
    assert_eq!(s.cx.doc.formula_of(&cover), None);
}
