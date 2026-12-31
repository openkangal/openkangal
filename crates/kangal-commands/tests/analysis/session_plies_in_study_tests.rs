// SPDX-License-Identifier: AGPL-3.0-or-later
//! A study takes over the layup of a part (docs/design/composites.md): a strip
//! with all fibres along it stretches as a bar of the ply does.

use crate::analysis::{FormCell, FormValues, Values, Weight};
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::steps::{choice, id_of, ok, run_of_lines, v, wall};
use crate::workspace::Workspace;
use glam::DVec3;

pub(crate) const LONG: f64 = 200.0;
pub(crate) const WIDE: f64 = 100.0;
pub(crate) const FORCE: f64 = 20_000.0;
/// Of the first material of a new layup, mm and MPa.
const PLY: f64 = 0.125;
const YOUNG: f64 = 181_000.0;
const STRENGTH: f64 = 1_500.0;

/// Sixteen layers along x on a sheet in the zx plane, and where their middle
/// lies along y. `cells`: typed into the values of the materials.
pub(crate) fn strip(cells: &[(&str, &str)]) -> (Workspace, f64) {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let line = run_of_lines(&[v(0.0, 0.0), v(LONG, 0.0)]);
    let sheet = wall(&mut ws, "xy plane", &line, WIDE);
    assert!(ws.run("cmp_layup"));
    ws.click(sheet, false);
    let across = id_of(&ws, "yz plane");
    ws.click(across, false);
    ws.set_field_text("f_layup_laminate", "[0_16]");
    for (cell, text) in cells {
        ws.set_field_text(&format!("f_layup_values[{cell}]"), text);
        // The dialog of the layup is still open.
        assert_eq!(ws.error, None);
    }
    let layup = ok(&mut ws);
    let shape = ws.cx.build.shape(layup).expect("a result");
    let (low, high) = shape.mesh.bounds().unwrap();
    (ws, 0.5 * (low.y + high.y))
}

/// Clamped at one end and pulled at the other: what is found and the notes.
pub(crate) fn pulled(ws: &mut Workspace, middle: f64, every: bool) -> (FormValues, Vec<String>) {
    // The part has no material: the plies have theirs.
    analyse(ws);
    assert!(begin_study(ws, "ana_case_thin_part"));
    ws.set_field("f_ana_thin_made_of", choice(1));
    ws.set_field("f_ana_thin_every", FieldValue::Bool(every));
    ws.ok();
    accepted(ws);
    assert!(ws.run("ana_clamp"));
    let end = |x: f64| DVec3::new(x, middle, 0.5 * WIDE);
    click_at(ws, end(0.0), -DVec3::X);
    ws.ok();
    accepted(ws);
    assert!(ws.run("ana_force"));
    click_at(ws, end(LONG), DVec3::X);
    ws.set_field("f_ana_force_x", FieldValue::Number(FORCE));
    ws.ok();
    accepted(ws);

    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    let Values::Form(found) = &solution.values else {
        panic!("no form");
    };
    (found.clone(), solution.notes.clone())
}

#[test]
pub(crate) fn a_study_takes_the_plies_of_a_part() {
    let (mut ws, middle) = strip(&[]);
    let thick = 16.0 * PLY;
    assert!((middle.abs() - 0.5 * thick).abs() < 1e-9);
    let (found, _) = pulled(&mut ws, middle, false);
    assert!(!found.tables.contains_key("criteria"));
    let stress = FORCE / (WIDE * thick);
    let longer = stress * LONG / YOUNG;
    let moved = found.numbers["max_displacement"][0];
    assert!((moved / longer - 1.0).abs() < 0.03, "{moved} for {longer}");
    // The clamp holds the strip across: there it gives way a little earlier.
    let most = STRENGTH / stress;
    let reserve = found.numbers["ply_reserve"][0];
    assert!(
        reserve < 1.01 * most && reserve > 0.5 * most,
        "{reserve} for {most}"
    );
    assert!(found.said.iter().any(|s| s.weight == Weight::Good));
    let row = &found.tables["plies"][0];
    assert!(matches!(&row[1], FormCell::Text(ply) if ply.starts_with("Ply.")));
}

/// Without a strength between the layers the study does not say that all holds,
/// and names what it left out; every criterion has its row.
#[test]
fn a_missing_strength_is_told_and_not_passed_over() {
    let (mut ws, middle) = strip(&[("#18, #1", "")]);
    let (found, notes) = pulled(&mut ws, middle, true);
    assert!(found.said.iter().all(|s| s.weight != Weight::Good));
    let what = "coming apart between the layers";
    assert!(found.said.iter().any(|s| s.text.contains(what)));
    assert!(notes.iter().any(|n| n.contains(what)), "{notes:?}");
    let rows = &found.tables["criteria"];
    assert_eq!(rows.len(), 9);
    let FormCell::Number(puck) = rows[0][2] else {
        panic!("{:?}", rows[0]);
    };
    assert!((puck / found.numbers["ply_reserve"][0] - 1.0).abs() < 1e-9);
    assert!(matches!(&rows[8][4], FormCell::Text(t) if t == "not judged"));
}
