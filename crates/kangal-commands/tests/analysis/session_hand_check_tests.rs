// SPDX-License-Identifier: AGPL-3.0-or-later
//! Compare with Hand Calculation (docs/design/hand-calculation.md) as a user
//! works: a steel cantilever of 120 by 20 by 10 beside the formula of a
//! beam. The sizes, the force and the material are proposed; the deflection
//! agrees, a typed length does not, and the check stays in the tree.

use super::bars::{analysis_of, clamp, push_down, Made};
use super::static_case_tests::{accepted, solve};
use crate::command::FieldValue;
use crate::workspace::Workspace;

const INPUTS: &str = "f_ana_hand_inputs";

fn result(ws: &Workspace, name: &str) -> Vec<String> {
    let rows = ws.list_rows("f_ana_hand_results");
    let mut texts = rows.into_iter().filter_map(|r| r.text);
    let row = texts.find(|t| t.starts_with(name)).expect("a result");
    row.split('\t').map(str::to_owned).collect()
}

fn solved_bar() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    solve(&mut ws);
    ws
}

#[test]
fn a_cantilever_agrees_with_its_formula() {
    let mut ws = solved_bar();
    assert!(ws.run("ana_hand"));
    // The beam held at one end is what is proposed, with the sizes of the
    // bar and its load.
    let sheet = ws.sheet(INPUTS);
    let value = |name: &str| {
        let row = sheet.rows.iter().find(|r| r.cells[0].text == name);
        row.unwrap_or_else(|| panic!("{name}")).cells[1]
            .text
            .clone()
    };
    assert!(value("Force").starts_with("100"), "{}", value("Force"));
    assert!(value("Length").starts_with("120"));
    assert!(value("Width").starts_with("20"));
    assert!(value("Height, along the bending").starts_with("10"));
    let deflection = result(&ws, "Largest deflection");
    let off: f64 = deflection[3].parse().expect("a difference");
    println!("{deflection:?} {}", ws.field_text("f_ana_hand_verdict"));
    assert!(off.abs() < 3.0, "{deflection:?}");

    // Another length is typed over the proposed one: they no longer agree.
    ws.set_field_text(&format!("{INPUTS}[Length, Value]"), "240");
    assert_eq!(ws.error, None);
    let off: f64 = result(&ws, "Largest deflection")[3].parse().unwrap();
    assert!(off < -80.0, "eight times as far by hand: {off}");
    ws.ok();
    accepted(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.hand_checks.len(), 1);
    assert_eq!(a.hand_checks[0].typed["length"], 240.0);
    let rows = ws.analysis_tree();
    assert!(rows.iter().any(|r| r.text == "Hand Calculation.1"));
    // An empty cell takes the proposed value again.
    let mut ws = solved_bar();
    assert!(ws.run("ana_hand"));
    ws.set_field_text(&format!("{INPUTS}[Length, Value]"), "240");
    ws.set_field_text(&format!("{INPUTS}[Length, Value]"), "");
    let off: f64 = result(&ws, "Largest deflection")[3].parse().unwrap();
    assert!(off.abs() < 3.0);
}

#[test]
fn a_part_without_a_result_is_worked_out_by_hand_alone() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(ws.run("ana_hand"));
    let options: &'static [&'static str] = &[];
    // Another formula: a round shaft, which the bar is not.
    let selected = kangal_handcalc::all()
        .position(|f| f.id == "shaft")
        .unwrap();
    ws.set_field("f_ana_hand_kind", FieldValue::Choice { options, selected });
    assert_eq!(result(&ws, "Largest shear stress")[2], "-");
    assert!(ws
        .field_text("f_ana_hand_verdict")
        .starts_with("Only by hand"));
}
