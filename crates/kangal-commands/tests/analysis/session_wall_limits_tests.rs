// SPDX-License-Identifier: AGPL-3.0-or-later
//! Limits through a Wall (docs/design/wall-limits.md), as a user works: a
//! steel cantilever of 120 by 20 by 10, 100 N down and 1000 N against its end.
//! In the middle the bending is 100 N times 60 mm over 20 * 10^2 / 6 mm3, 18
//! MPa, and the pressure 5 MPa.

use super::bars::{analysis_of, choose_row, clamp, press, push_down, Made};
use super::bolted_joint::face_at;
use super::results_tests::{cells, number, report};
use super::static_case_tests::{accepted, solve, tree_row};
use crate::analysis::KeptResult;
use crate::command::{FieldValue, FileRequest};
use crate::naming::SubRef;
use crate::workspace::Workspace;
use glam::DVec3;

fn material_name(ws: &Workspace) -> String {
    let a = ws.cx.doc.analysis().unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let own = crate::analysis_state::material(a, &a.studies[0], source);
    own.unwrap().name.clone()
}

/// Limits of a material that bears 40 MPa.
fn rules(material: &str) -> String {
    format!(
        r#"{{"name": "Limits of a test", "number": "mises",
        "S": {{"{material}": {{"T": [0, 100], "S": [40, 40]}}}},
        "cases": [{{"name": "design", "k": 1}}, {{"name": "test", "k": 1.25}}],
        "checks": [
            {{"take": "Pm", "limit": "k*S"}},
            {{"take": "PL", "limit": "1.5*k*S"}},
            {{"take": "PL+Pb", "limit": "1.5*k*S"}},
            {{"take": "P+Q", "limit": "3*S", "range": true}}],
        "own": [{{"name": "Slenderness", "value": "Pm * (t / (5 mm))", "limit": "0.5*S"}}]}}"#
    )
}

fn solved_bar() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    press(&mut ws, 1000.0);
    solve(&mut ws);
    ws
}

/// The value and the used share of check `name`.
fn check(ws: &Workspace, name: &str) -> [f64; 2] {
    let all = cells(ws, "f_wall_table");
    let own = all.iter().find(|r| r[0] == name);
    let own = own.unwrap_or_else(|| panic!("no {name} in {all:?}"));
    [number(&own[4]), number(&own[6])]
}

/// A click in the middle of the upper face.
fn click_top(ws: &mut Workspace) {
    let at = DVec3::new(60.0, 10.0, 10.0);
    let (feature, face) = face_at(ws, at, DVec3::Z);
    ws.click_sub_at(feature, SubRef::Face(face), at, false);
}

fn close(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() < by, "{a} instead of {b}");
}

#[test]
fn a_bent_wall_is_held_against_the_limits_of_a_file() {
    let mut ws = solved_bar();
    let file = rules(&material_name(&ws));
    assert!(ws.run("ana_wall_limits"));
    ws.press("f_wall_open");
    let asked = ws.take_file_request();
    assert!(matches!(
        asked,
        Some(FileRequest::Text {
            field: "f_wall_file",
            ..
        })
    ));
    ws.text_file("f_wall_file", "limits.json", &file);
    assert_eq!(ws.field_text("f_wall_file"), "Limits of a test");
    // One click: the line goes through to the other side.
    click_top(&mut ws);
    let lines = cells(&ws, "f_wall_lines");
    assert_eq!(lines.len(), 1);
    close(number(&lines[0][1]), 10.0, 1e-6);

    let [mean, used] = check(&ws, "Pm");
    close(mean, 5.07, 0.3);
    close(used, 100.0 * mean / 40.0, 0.2);
    let [bent, used] = check(&ws, "PL+Pb");
    close(bent, 23.0, 0.8);
    close(used, 100.0 * bent / 60.0, 0.2);
    // The one state against the empty one.
    let [swing, used] = check(&ws, "P+Q");
    close(swing, bent, 1e-6);
    close(used, 100.0 * swing / 120.0, 0.2);
    let [own, _] = check(&ws, "Slenderness");
    close(own, 2.0 * mean, 0.02);
    assert!(ws.field_text("f_wall_verdict").contains("holds"));

    // The other case bears a quarter more, and at a change of shape the
    // bending no longer counts by itself.
    choose_row(&mut ws, "f_wall_case", 1);
    close(check(&ws, "Pm")[1], 100.0 * mean / 50.0, 0.2);
    choose_row(&mut ws, "f_wall_lines", 0);
    ws.set_field("f_wall_at_change", FieldValue::Bool(true));
    let names: Vec<String> = cells(&ws, "f_wall_table")
        .iter()
        .map(|r| r[0].clone())
        .collect();
    assert!(names.contains(&"PL".to_owned()) && !names.contains(&"PL+Pb".to_owned()));
    ws.ok();
    accepted(&ws);

    let a = ws.cx.doc.analysis().unwrap();
    assert!(matches!(&a.studies[0].kept[0].what, KeptResult::Limits(l)
        if l.case == "test" && l.lines[0].at_change && l.rules == file));
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert_eq!(back.analysis(), ws.cx.doc.analysis());
    let page = report(&mut ws);
    assert!(page.contains("Limits.1") && page.contains("Limits of a test"));
    let row = tree_row(&ws, "Limits.1").item.unwrap();
    ws.click(row, false);
    assert!(ws.run("ana_edit"));
    assert_eq!(ws.active_id(), Some("ana_wall_limits"));
    assert_eq!(cells(&ws, "f_wall_lines").len(), 1);
}

#[test]
fn a_file_that_cannot_be_used_says_why() {
    let mut ws = solved_bar();
    assert!(ws.run("ana_wall_limits"));
    ws.text_file("f_wall_file", "", "{\"name\": \"x\"");
    assert!(ws.field_text("f_wall_fault").contains("cannot be read"));
    // A good one for another material.
    ws.text_file("f_wall_file", "", &rules("cheese"));
    click_top(&mut ws);
    assert!(cells(&ws, "f_wall_table").is_empty());
    let notes = cells(&ws, "f_wall_notes");
    assert!(notes[0][0].contains("no strength of"), "{notes:?}");
    ws.press("f_wall_example");
    let Some(FileRequest::Export { bytes, .. }) = ws.take_file_request() else {
        panic!("no example");
    };
    let text = String::from_utf8(bytes).unwrap();
    ws.text_file("f_wall_file", "", &text);
    assert!(ws.field_text("f_wall_file").contains("made up"));
}

/// Sums name the loads; the same study counts by the factor of its group.
#[test]
fn a_sum_takes_a_study_by_its_name_in_the_file() {
    let mut ws = solved_bar();
    let file = rules(&material_name(&ws));
    let end = file.rfind('}').unwrap();
    let sums = r#", "sums": [{"name": "s", "factors": {"use": 1.5, "wind": 1}}]}"#;
    assert!(ws.run("ana_wall_limits"));
    ws.text_file("f_wall_file", "", &format!("{}{sums}", &file[..end]));
    click_top(&mut ws);
    assert!(
        cells(&ws, "f_wall_table").is_empty(),
        "no study is called so"
    );
    choose_row(&mut ws, "f_wall_loads", 0);
    ws.set_field_text("f_wall_group", "use");
    close(check(&ws, "Pm")[0], 1.5 * 5.07, 0.4);
    let notes = cells(&ws, "f_wall_notes");
    assert!(notes.iter().any(|n| n[0].contains("wind")), "{notes:?}");
}
