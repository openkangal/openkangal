// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cell Constants and Material from Cell in the window
//! (docs/design/even-cell.md).

use crate::analysis::{FormCell, FormValues, Weight};
use crate::bars::{analysis_of, Made};
use crate::bladed_wheel_tests::{change, solved};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

fn number(v: &FormValues, id: &str) -> f64 {
    v.numbers[id][0]
}

fn choice(selected: usize) -> FieldValue {
    let options: &'static [&'static str] = &[];
    FieldValue::Choice { options, selected }
}

fn cell(kind: usize) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_cell"));
    ws.set_field("f_ana_cell_kind", choice(kind));
    ws.ok();
    accepted(&ws);
    ws
}

/// Bars along the edges, over three shares, and the material made of one.
#[test]
fn a_lattice_becomes_a_material() {
    let mut ws = cell(6);
    let whole = |value| FieldValue::Integer {
        value,
        min: 0,
        max: 100,
    };
    change(&mut ws, "f_ana_cell_voxels", whole(16));
    change(&mut ws, "f_ana_cell_steps", whole(3));
    change(&mut ws, "f_ana_cell_most", FieldValue::Number(30.0));
    let v = solved(&mut ws);
    // Shares of 10, 20 and 30 %, the wanted one among them.
    let rows = &v.tables["constants"];
    assert_eq!(rows.len(), 3);
    assert!((number(&v, "share") - 20.0).abs() < 1.5);
    let [x, y, z] = ["young_x", "young_y", "young_z"].map(|id| number(&v, id));
    assert!((y / x - 1.0).abs() < 1e-3 && (z / x - 1.0).abs() < 1e-3);
    let most = number(&v, "of_most");
    assert!(most > 10.0 && most < 100.0, "{most}");
    assert_eq!(v.charts["young"].len(), 1, "one line for all axes");

    assert!(ws.run("ana_cell_material"));
    let own = |ws: &Workspace| ws.cx.library.find("Core");
    assert!(own(&ws).is_none());
    ws.set_field_text("f_ana_cell_name", "Core");
    ws.ok();
    accepted(&ws);
    let made = own(&ws).unwrap();
    let FormCell::Number(density) = rows[1][1] else {
        panic!("a density");
    };
    assert!((made.density / density - 1.0).abs() < 1e-9);
    assert!((made.young_modulus / x - 1.0).abs() < 1e-9);
    assert!(made
        .full_data()
        .elasticity
        .is_some_and(|e| !e.is_isotropic()));
}

/// A honeycomb is a formula: nothing is asked of voxels.
#[test]
fn a_honeycomb_is_worked_out_by_formula() {
    let mut ws = cell(11);
    let v = solved(&mut ws);
    // Foil of 0.05 mm on hexagons of 5 mm across: 8/3 of the one over the other.
    assert!((number(&v, "share") / 2.667 - 1.0).abs() < 1e-3);
    let ribbon = number(&v, "shear_yz") / number(&v, "shear_xz");
    assert!((ribbon - 1.5).abs() < 1e-9);
    assert!(!v.numbers.contains_key("change"));
    assert!(v.said.iter().all(|s| s.weight == Weight::Note));
    let id = ws.current_study().unwrap();
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"));
    let has = |ws: &Workspace, key| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(has(&ws, "f_ana_cell_foil") && !has(&ws, "f_ana_cell_voxels"));
    ws.cancel();
    // Foil as thick as the cell is no honeycomb.
    change(&mut ws, "f_ana_cell_foil", FieldValue::Length(3.0));
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_ne!(
        ws.analysis_status(),
        Some(crate::analysis_state::Status::UpToDate)
    );
}

/// The body fills its own box: what comes out is its material.
#[test]
fn a_box_that_repeats_is_solid() {
    let mut ws = cell(12);
    let voxels = FieldValue::Integer {
        value: 12,
        min: 12,
        max: 96,
    };
    change(&mut ws, "f_ana_cell_voxels", voxels);
    let v = solved(&mut ws);
    assert!((number(&v, "share") - 100.0).abs() < 1.0);
    let (e, g) = (number(&v, "young_x"), number(&v, "shear_xy"));
    assert!(e > 1000.0 && g < e, "{e} {g}");
}
