// SPDX-License-Identifier: AGPL-3.0-or-later
//! Looking inside a result (docs/design/looking-inside.md) as a user does it:
//! a slanted section, what a value adds up to, and a formula of one's own, on
//! a steel bar of 20 by 10 by 120 under 50 MPa.

use crate::analysis::{KeptResult, Shown};
use crate::bars::{analysis_of, clamp, press, Made, LENGTH};
use crate::command::FieldValue;
use crate::results_tests::{cells, set_choice};
use crate::workspace::Workspace;

const INSIDE: &str = "f_ana_inside";

/// The bar pressed along itself, with Results open.
fn pressed() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    press(&mut ws, 10_000.0);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id() != Some("ana_results") {
        assert!(ws.run("ana_results"));
    }
    ws
}

fn inside(ws: &Workspace, what: &str) -> String {
    let all = cells(ws, INSIDE);
    let row = all.iter().find(|r| r[0] == what);
    row.unwrap_or_else(|| panic!("no {what} in {all:?}"))[1].clone()
}

fn first(text: &str) -> f64 {
    let word = text.split_whitespace().next().unwrap_or("");
    word.replace(',', "").parse().unwrap_or(f64::NAN)
}

fn near(text: &str, wanted: f64, part: f64) {
    let v = first(text);
    assert!(
        (v - wanted).abs() <= part * wanted.abs(),
        "{text} is not {wanted}"
    );
}

/// Square to (1, 0, 1) the bar of 20 by 10 has a section of 200 times the root
/// of 2.
#[test]
fn a_slanted_section_has_its_area() {
    let mut ws = pressed();
    set_choice(&mut ws, "f_ana_cut", "ana_cut_own");
    ws.set_field("f_ana_cut_way_x", FieldValue::Number(1.0));
    near(&inside(&ws, "Area of the section"), 200.0, 1e-3);
    ws.set_field("f_ana_cut_way_z", FieldValue::Number(1.0));
    near(
        &inside(&ws, "Area of the section"),
        200.0 * 2.0_f64.sqrt(),
        1e-3,
    );
    near(&inside(&ws, "Volume of the bodies"), 200.0 * LENGTH, 1e-3);
    // Three zeros are no direction: the plane stays.
    ws.set_field("f_ana_cut_way_z", FieldValue::Number(0.0));
    ws.set_field("f_ana_cut_way_x", FieldValue::Number(0.0));
    near(&inside(&ws, "Area of the section"), 200.0, 1e-3);
}

/// The pressure of 10 kN on 200 mm2 is the mean over any section.
#[test]
fn a_formula_of_ones_own_is_checked_shown_and_kept() {
    let mut ws = pressed();
    ws.set_field("f_ana_own", FieldValue::Bool(true));
    assert!(ws.field_text("f_ana_own_names").contains("S.xx"));
    ws.set_field_text("f_ana_own_text", "-S.xx");
    // Its unit is asked for by what is wrong.
    assert!(ws.field_text("f_ana_own_said").contains("a pressure"));
    ws.set_field_text("f_ana_own_unit", "MPa");
    assert_eq!(ws.field_text("f_ana_own_said"), "");
    set_choice(&mut ws, "f_ana_cut", "ana_cut_x");
    near(&inside(&ws, "Mean by area"), 50.0, 0.01);
    ws.set_field_text("f_ana_own_text", "S.xx + x");
    assert!(ws.field_text("f_ana_own_said").contains("a length"));
    ws.set_field_text("f_ana_own_text", "mises(S) / Yield");
    ws.set_field_text("f_ana_own_unit", "");
    ws.set_field_text("f_ana_own_name", "Used");
    ws.press("f_ana_keep");
    assert_eq!(ws.error, None);
    let a = ws.cx.doc.analysis().unwrap();
    let kept = a.studies[0].kept.last().unwrap();
    let KeptResult::Picture(p) = &kept.what else {
        panic!("{kept:?}");
    };
    let own = p.own.as_ref().unwrap();
    assert_eq!((p.shown, own.name.as_str()), (Shown::Own, "Used"));
    assert!(p.cut.is_some());
}

/// Without the movement as a whole the bar is pressed together about its
/// middle: 50 MPa on 120 mm are some 0.03 mm in all.
#[test]
fn the_movement_as_a_whole_is_told() {
    let mut ws = pressed();
    ws.set_field("f_ana_still", FieldValue::Bool(true));
    let moved = inside(&ws, "Moved as a whole by");
    assert!(first(&moved) < 0.0, "{moved}");
    assert!(inside(&ws, "Turned as a whole").contains("about"));
}
