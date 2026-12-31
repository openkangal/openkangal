// SPDX-License-Identifier: AGPL-3.0-or-later
//! Crack Growth study in the window (docs/design/cracks.md): a pulled bar of
//! S355 with a crack in the middle of its top, its stress read from the
//! computed bar and typed, and beside its hand calculation.

use crate::analysis::FormValues;
use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, press, Made};
use crate::bladed_wheel_tests::{change, solved};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::fatigue_tests::material;
use crate::static_case_tests::{accepted, solve};
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::DVec3;

pub(super) fn place(ws: &mut Workspace) {
    assert!(ws.run("ana_crack_place"));
    click_at(ws, DVec3::new(60.0, 10.0, 10.0), DVec3::Z);
    let options: &'static [&'static str] = &[];
    let point = FieldValue::Choice {
        options,
        selected: 1,
    };
    ws.set_field("f_ana_crack_at", point);
    for (key, v) in [
        ("f_ana_crack_x", 60.0),
        ("f_ana_crack_y", 10.0),
        ("f_ana_crack_z", 10.0),
    ] {
        ws.set_field(key, FieldValue::Length(v));
    }
    ws.ok();
    accepted(ws);
}

/// The bar under 200 MPa with a case about a crack, of the kind named.
pub(super) fn cracked(kind: &str) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    material(&mut ws, "Steel S355");
    clamp(&mut ws);
    press(&mut ws, -40_000.0);
    solve(&mut ws);
    assert!(ws.disabled_reason("ana_crack_place").is_some());
    assert!(ws.run("ana_study_from"));
    choose(&mut ws, "f_ana_study_from", kind);
    ws.ok();
    ws.ok();
    accepted(&ws);
    ws
}

pub(super) fn number(v: &FormValues, id: &str) -> f64 {
    v.numbers[id][0]
}

#[test]
fn a_crack_read_from_the_part_is_the_one_typed() {
    let mut ws = cracked("Crack Growth");
    place(&mut ws);
    let read = solved(&mut ws);
    assert!((number(&read, "thickness") - 10.0).abs() < 1e-3);
    assert!((number(&read, "width") - 20.0).abs() < 1e-3);
    let options: &'static [&'static str] = &[];
    let typed = FieldValue::Choice {
        options,
        selected: 0,
    };
    change(&mut ws, "f_ana_crack_stress", typed);
    change(&mut ws, "f_ana_crack_pull", FieldValue::Number(200.0));
    change(&mut ws, "f_ana_crack_width", FieldValue::Length(20.0));
    let typed = solved(&mut ws);
    for id in ["largest_k", "safety"] {
        let part = number(&read, id) / number(&typed, id);
        assert!((part - 1.0).abs() < 0.02, "{id}: {part}");
    }
    let part = number(&read, "life") / number(&typed, "life");
    assert!((part - 1.0).abs() < 0.06, "life: {part}");

    // Results without a picture: numbers, tables and charts.
    assert!(ws.run("ana_results"));
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(&mut ws, "f_ana_cases", "Crack Growth.1");
    }
    assert!(!ws.field_text("ana_crack_safety").is_empty());
    assert!(!ws.list_rows("f_ana_crack_growth_table").is_empty());
    ws.cancel();

    // The formula for cracks is what stands beside it.
    assert!(ws.run("ana_hand"));
    let rows = ws.list_rows("f_ana_hand_results");
    let mut texts = rows.into_iter().filter_map(|r| r.text);
    let row = texts.find(|t| t.starts_with("Largest stress intensity"));
    let row = row.expect("the formula of a crack is proposed");
    assert!(!row.ends_with('-'), "{row}");
}

#[test]
fn a_case_that_knows_no_place_says_so() {
    let mut ws = cracked("Crack Growth");
    assert!(ws.run("ana_compute"));
    ws.ok();
    let Some(Status::Failed(why)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert!(why.contains("Crack Place"), "{why}");
}

/// Blocks that are all alike are the even cycles, so many in each repeat.
#[test]
fn like_blocks_are_even_cycles() {
    let mut ws = cracked("Crack Growth");
    place(&mut ws);
    let even = number(&solved(&mut ws), "life");
    let options: &'static [&'static str] = &[];
    let blocks = FieldValue::Choice {
        options,
        selected: 1,
    };
    change(&mut ws, "f_ana_crack_loads", blocks);
    assert!(ws.run("ana_crack_blocks"), "{:?}", ws.error);
    ws.set_field_text("f_ana_crack_blocks_rows", "6 1 0; 4 1 0");
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    let part = 10.0 * number(&v, "life") / even;
    assert!((part - 1.0).abs() < 1e-6, "{part}");
    assert!(v
        .said
        .iter()
        .any(|s| s.text.contains("repeats of 10 cycles")));
}

/// A pressure in the crack does what as much more pull across the wall does.
#[test]
fn a_pressure_in_the_crack_is_a_pull_more() {
    let mut ws = cracked("Crack Growth");
    place(&mut ws);
    let options: &'static [&'static str] = &[];
    let chosen = |selected| FieldValue::Choice { options, selected };
    change(&mut ws, "f_ana_crack_stress", chosen(0));
    change(&mut ws, "f_ana_crack_pull", FieldValue::Number(150.0));
    let alone = number(&solved(&mut ws), "largest_k");
    change(&mut ws, "f_ana_crack_enters", chosen(2));
    change(&mut ws, "f_ana_crack_entering", FieldValue::Number(50.0));
    let both = solved(&mut ws);
    let part = number(&both, "largest_k") / alone;
    assert!((part - 200.0 / 150.0).abs() < 1e-9, "{part}");
    assert!(both.said.iter().any(|s| s.text.contains("50.000 MPa")));

    // The top of the bar carries no pressure that could enter.
    change(&mut ws, "f_ana_crack_stress", chosen(1));
    change(&mut ws, "f_ana_crack_enters", chosen(1));
    assert!(ws.run("ana_compute"));
    ws.ok();
    let Some(Status::Failed(why)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert!(why.contains("no pressure on the faces"), "{why}");
}
