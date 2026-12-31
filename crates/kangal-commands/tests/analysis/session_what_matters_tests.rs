// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plans of designs and What Matters in Parameter Study (docs/design/
//! parameter-study.md): a steel bar pushed at its top, whose deflection goes
//! with the force and with the third power of the height.

use super::any_number_tests::standing;
use super::bars::choose_row;
use super::parameter_study_tests::{choose_named, study};
use crate::command::FieldValue;
use crate::workspace::Workspace;

fn choose(ws: &mut Workspace, key: &'static str, selected: usize) {
    let options = &[];
    ws.set_field(key, FieldValue::Choice { options, selected });
    assert_eq!(ws.error, None);
}

/// What is called `find` runs from `from` to `to`.
fn over(ws: &mut Workspace, find: &str, from: FieldValue, to: FieldValue) {
    ws.set_field_text("f_ana_vary_find", find);
    choose_row(ws, "f_ana_vary_offered", 0);
    ws.set_field("f_ana_vary_from", from);
    ws.set_field("f_ana_vary_to", to);
    assert_eq!(ws.error, None);
}

#[test]
fn a_plan_tells_whether_height_or_force_matters() {
    let mut ws = standing();
    assert!(ws.run("ana_vary"));
    over(
        &mut ws,
        "Force Y",
        FieldValue::Number(80.0),
        FieldValue::Number(120.0),
    );
    let (from, to) = (FieldValue::Length(100.0), FieldValue::Length(140.0));
    over(&mut ws, "Pad FirstLimit", from, to);
    // Corners and star: nine designs, told before they are computed.
    choose(&mut ws, "f_ana_vary_designs", 5);
    assert!(ws.field_text("f_ana_vary_total").starts_with('9'));
    assert!(!ws.field_text("f_ana_plan_told").is_empty());
    ws.press("f_ana_vary_compute");
    assert_eq!(ws.error, None);
    assert_eq!(study(&ws).outcome.expect("a table").rows.len(), 9);
    choose_named(&mut ws, "f_ana_vary_results", "Displacement");
    choose(&mut ws, "f_ana_matters_fit", 2);
    ws.press("f_ana_matters_read");
    assert_eq!(ws.error, None);
    let words = ws.field_text("f_ana_matters_trust");
    assert!(words.starts_with("Yes"), "{words}");
    let rows = ws.list_rows("f_ana_matters_table");
    let first = rows[0].text.clone().unwrap();
    assert!(first.starts_with("Pad.1"), "{first}");
    assert_eq!(ws.chart("f_ana_matters_chart").series.len(), 2);
    choose(&mut ws, "f_ana_matters_show", 2);
    assert_eq!(ws.list_rows("f_ana_matters_table").len(), 9);
    // The height alone no longer foretells what the force does; what was read
    // before is gone.
    choose_row(&mut ws, "f_ana_matters_inputs", 0);
    assert!(ws.field_text("f_ana_matters_trust").is_empty());
}
