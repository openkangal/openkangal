// SPDX-License-Identifier: AGPL-3.0-or-later
//! The material of an analysis (docs/design/materials.md): one of its own
//! from the material window, and its values at a temperature.

use super::static_case_tests::{accepted, bracket_and_analysis, set_up, solve};
use crate::analysis_state::Status;
use crate::command::FieldValue;
use crate::workspace::Workspace;

const HOT_STEEL: &str = "Steel S355, 20 to 600 \u{b0}C";

/// Sets the temperature of the materials in Analysis Material.
fn values_at(ws: &mut Workspace, celsius: f64) {
    assert!(ws.run("ana_material"));
    ws.set_field("f_ana_material_temperature", FieldValue::Number(celsius));
}

#[test]
fn a_hot_bracket_bends_more_as_its_modulus_falls() {
    let (mut ws, part, ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    // The window gives the study a material of its own.
    assert!(ws.run("materials"));
    ws.set_field_text("f_matw_search", HOT_STEEL);
    let rows = ws.list_rows("f_matw_tree");
    let at = rows
        .iter()
        .position(|r| r.text.as_deref() == Some(HOT_STEEL));
    let (rows, selected) = (rows.len(), Some(at.expect("it is found")));
    ws.set_field("f_matw_tree", FieldValue::List { rows, selected });
    ws.press("f_matw_apply_study");
    assert_eq!(ws.error, None);
    ws.ok();
    accepted(&ws);
    let cold = solve(&mut ws);
    values_at(&mut ws, 400.0);
    assert_eq!(ws.field_text("f_mat_young"), "147000 MPa");
    ws.ok();
    accepted(&ws);
    assert_eq!(
        ws.analysis_status(),
        Some(Status::OutOfDate { computed: true })
    );
    let hot = solve(&mut ws);
    // Linear: the deflection goes with 1/E, 210000 and 147000 MPa; the stress
    // under a given load does not change.
    let ratio = hot.max_displacement / cold.max_displacement;
    assert!((ratio - 210.0 / 147.0).abs() < 1e-6, "{ratio}");
    assert!((hot.max_von_mises / cold.max_von_mises - 1.0).abs() < 1e-6);
    // The file keeps both; beyond the table there is no material.
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.temperature, Some(400.0));
    values_at(&mut ws, 700.0);
    ws.ok();
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    assert!(ws.run("undo"));
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    // The part has what it had.
    ws.activate_document(part);
    let own = ws.cx.doc.state.materials.part.as_ref();
    assert_eq!(own.map(|m| m.name.as_str()), Some("Steel"));
    ws.activate_document(ana);
}
