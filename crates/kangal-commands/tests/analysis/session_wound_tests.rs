// SPDX-License-Identifier: AGPL-3.0-or-later
//! Winding, Curing and Cured Corner in the window (docs/design/winding-and-curing.md):
//! studies without a body, from their usual settings.

use crate::analysis::{FormValues, StudyForm, Values, CURED_CORNER, CURING, WINDING};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::rotor_tests::solution_of;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

fn alone(command: &str) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    assert!(ws.run("new_analysis"));
    ws.ok();
    accepted(&ws);
    assert!(begin_study(&mut ws, command));
    ws.ok();
    accepted(&ws);
    ws
}

fn solved(ws: &mut Workspace, form: &StudyForm) -> FormValues {
    match solution_of(ws).values {
        Values::Form(v) => {
            assert!(v.fits(form));
            v
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_layer_is_wound_over_its_ends() {
    let mut ws = alone("ana_case_winding");
    let v = solved(&mut ws, &WINDING);
    assert!((v.numbers["thickest"][0] - 8.139_264).abs() < 1e-5);
    assert_eq!(v.charts.len(), 2);
    // Pressure asks for the strength of the layer, and gives a first size.
    let id = ws.current_study().unwrap();
    assert!(ws.edit_study(id));
    let asks = |ws: &Workspace| {
        let rows = ws.dialog().unwrap();
        rows.iter().any(|f| f.key == "f_ana_winding_strength")
    };
    assert!(!asks(&ws));
    ws.set_field("f_ana_winding_pressure", FieldValue::Number(70.0));
    assert!(asks(&ws));
    ws.set_field("f_ana_winding_strength", FieldValue::Number(2000.0));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws, &WINDING);
    // By hand: P R / (2 s cos² a) with sin a = 0.25.
    let helical = 70.0 * 100.0 / (2.0 * 2000.0 * (1.0 - 0.0625));
    assert!((v.numbers["helical"][0] - helical).abs() < 1e-9);
}

#[test]
fn a_laminate_cures_and_its_corner_closes() {
    let mut ws = alone("ana_case_curing");
    let v = solved(&mut ws, &CURING);
    assert!(v.numbers["cured"][0] > 90.0);
    assert!(v.numbers["above"][0] > 0.0);
    let sets = v.numbers["sets_at"][0];

    let mut ws = alone("ana_case_cured_corner");
    let id = ws.current_study().unwrap();
    assert!(ws.edit_study(id));
    ws.set_field("f_ana_corner_sets_at", FieldValue::Number(sets));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws, &CURED_CORNER);
    let warmer = 293.15 - sets;
    let turn = (1.0 + 3e-6 * warmer) / (1.0 + 35e-6 * warmer) - 1.0;
    assert!((v.numbers["closes"][0] - 90.0 * turn).abs() < 1e-9);
}
