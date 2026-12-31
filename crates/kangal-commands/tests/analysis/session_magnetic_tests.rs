// SPDX-License-Identifier: AGPL-3.0-or-later
//! Magnetic Field study in the window (docs/design/electro.md): a square
//! magnet, and a bar with a current.

use crate::analysis::{FormCell, FormValues, Values};
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::material::{apply, builtin, Target};
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

pub(super) const SIDE: f64 = 20.0;
pub(super) const HIGH: f64 = 10.0;

pub(super) fn block(material: &str) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let square = rectangle(DVec2::ZERO, DVec2::splat(SIDE));
    pad(&mut ws, false, square, HIGH);
    let own = builtin(material).unwrap();
    apply(&mut ws.cx.doc, &[Target::Part], Some(&own));
    analyse(&mut ws);
    ws
}

/// Clicks an end of the block while a dialog asks for faces.
pub(super) fn pick(ws: &mut Workspace, top: bool) {
    let (z, way) = if top {
        (HIGH, DVec3::Z)
    } else {
        (0.0, -DVec3::Z)
    };
    click_at(ws, DVec3::new(0.5 * SIDE, 0.5 * SIDE, z), way);
}

pub(super) fn solved(ws: &mut Workspace) -> FormValues {
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    match &study.solution.as_ref().unwrap().values {
        Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_magnet_alone_has_its_field_and_works_against_itself() {
    let mut ws = block("Magnet NdFeB N42");
    assert!(ws.disabled_reason("ana_magnet").is_some());
    assert!(begin_study(&mut ws, "ana_case_magnetic"));
    ws.ok();
    accepted(&ws);
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    assert!(ws.run("ana_magnet"));
    pick(&mut ws, true);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let strongest = v.numbers["strongest"][0];
    assert!(strongest > 0.5 && strongest < 2.0, "{strongest} T");
    let used = v.numbers["coercivity_used"][0];
    assert!(used > 0.3 && used < 1.2, "{used}");
    // Alone in space nothing pulls it.
    assert!(v.numbers["pull"][0] < 1.0);

    assert!(ws.run("ana_results"));
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(&mut ws, "f_ana_cases", "Magnetic Field.1");
    }
    assert_eq!(ws.list_rows("f_ana_flux_table").len(), 2);
    assert!(!ws.field_text("ana_magnetic_strongest").is_empty());
    assert!(ws.preview.is_some());
    ws.cancel();
}

/// `R = ρ L / A`, and the field of a piece of a wire.
#[test]
fn a_bar_with_a_current_has_a_resistance_and_an_inductance() {
    let mut ws = block("Copper Cu-ETP");
    assert!(begin_study(&mut ws, "ana_case_magnetic"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_current_in"));
    pick(&mut ws, false);
    ws.set_field("f_ana_current", FieldValue::Number(200.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_current_out"));
    pick(&mut ws, true);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let row = &v.tables["windings"][0];
    let number = |at: usize| match &row[at] {
        FormCell::Number(n) => *n,
        other => panic!("{other:?}"),
    };
    let copper = builtin("Copper Cu-ETP").unwrap().full_data();
    let resistivity = copper.resistivity_at(293.15).unwrap();
    let wanted = resistivity * HIGH / (SIDE * SIDE);
    assert!((number(4) / wanted - 1.0).abs() < 1e-6, "{}", number(4));
    assert!((v.numbers["loss"][0] / (4e4 * wanted) - 1.0).abs() < 1e-6);
    let inductance = v.numbers["inductance"][0];
    assert!(inductance > 0.0 && inductance < 1e-4, "{inductance} mH");
    // It ends inside the room, and that is said.
    assert!(v.said.iter().any(|s| s.text.contains("inside the room")));
}

#[test]
fn steel_without_a_curve_is_asked_for() {
    let mut ws = block("Steel C45");
    assert!(begin_study(&mut ws, "ana_case_magnetic"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_magnet"));
    pick(&mut ws, true);
    ws.ok();
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
}

/// A typed number of the open dialog.
fn typed(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

/// Made hot once, the magnet is weaker when it is cold again.
#[test]
fn a_magnet_that_was_hot_has_less_left() {
    let left = |before: bool| {
        let mut ws = block("Magnet NdFeB N42");
        assert!(begin_study(&mut ws, "ana_case_magnetic"));
        if before {
            ws.set_field("f_ana_magnets_before", FieldValue::Bool(true));
            // 80 degrees C, the most its data say something about.
            typed(&mut ws, "f_ana_magnets_before_at", 353.0);
        }
        ws.ok();
        accepted(&ws);
        assert!(ws.run("ana_magnet"));
        pick(&mut ws, true);
        ws.ok();
        accepted(&ws);
        let v = solved(&mut ws);
        assert_eq!(v.tables["magnets"].len(), 1);
        v.numbers["remanence_left"][0]
    };
    let [cold, hot] = [false, true].map(left);
    assert!(cold > 0.8 && cold <= 1.0, "{cold}");
    assert!(hot < cold - 0.05 && hot > 0.0, "{hot} after {cold}");
}

/// A block in the field of the earth gathers it; a stack leads it worse
/// through its sheets than along them.
#[test]
fn a_block_in_a_field_from_outside() {
    let strongest = |key: &'static str, stacked: bool| {
        let mut ws = block("Steel S235");
        assert!(begin_study(&mut ws, "ana_case_magnetic"));
        ws.ok();
        accepted(&ws);
        assert!(ws.run("ana_outer_field"));
        typed(&mut ws, key, 0.001);
        ws.ok();
        accepted(&ws);
        if stacked {
            assert!(ws.run("ana_sheet_stack"));
            pick(&mut ws, true);
            typed(&mut ws, "f_ana_stack_filled", 0.9);
            ws.ok();
            accepted(&ws);
        }
        let v = solved(&mut ws);
        assert_eq!(v.said.iter().any(|s| s.text.contains("sheets")), stacked);
        // Nothing is closed in, and an even field pulls nothing.
        assert!(!v.numbers.contains_key("shielding"));
        assert!(v.numbers["pull"][0] < 0.05);
        v.numbers["strongest"][0]
    };
    let [solid, through] = [false, true].map(|s| strongest("f_ana_outer_z", s));
    assert!(solid > 0.0015 && through > 0.001, "{solid} {through}");
    assert!(through < solid);
    let along = strongest("f_ana_outer_x", true);
    assert!(along > through, "{along} {through}");
}
