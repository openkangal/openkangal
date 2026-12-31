// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blade Passage study in the window (docs/design/blade-passage.md).

use crate::analysis::{Filled, Load, BLOWING};
use crate::bars::{analysis_of, Made};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

fn has(ws: &Workspace, key: &str) -> bool {
    ws.dialog().unwrap().iter().any(|f| f.key == key)
}

fn choose(ws: &mut Workspace, key: &'static str, selected: usize) {
    let options: &'static [&'static str] = &[];
    ws.set_field(key, FieldValue::Choice { options, selected });
}

/// What does not go with a wheel is not asked for, and a wheel without anything
/// that leaves outwards says what it lacks.
#[test]
fn a_passage_is_set_up() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_passage"));
    assert!(has(&ws, "f_ana_passage_gap") && !has(&ws, "f_ana_fluid_density"));
    choose(&mut ws, "f_ana_passage_fluid", 2);
    assert!(has(&ws, "f_ana_fluid_density"));
    assert!(!has(&ws, "f_ana_passage_lowest"));
    ws.set_field(
        "f_ana_passage_points",
        FieldValue::Integer {
            value: 4,
            min: 1,
            max: 12,
        },
    );
    assert!(has(&ws, "f_ana_passage_lowest") && has(&ws, "f_ana_passage_highest"));
    choose(&mut ws, "f_ana_passage_leaves", 1);
    assert!(!has(&ws, "f_ana_passage_gap") && !has(&ws, "f_ana_passage_behind"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert!(
        ws.error.is_some(),
        "outwards without a housing was computed"
    );
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    assert!(study.solution.is_none());
}

/// Rows of their own go into the case, and a gas that is pressed together asks for what
/// belongs to it.
#[test]
fn a_stage_is_set_up() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_passage"));
    assert!(has(&ws, "f_ana_passage_lines") && !has(&ws, "f_ana_passage_slowest"));
    assert!(!has(&ws, "f_ana_passage_warm_walls") && !has(&ws, "f_ana_flame_air_ratio"));
    choose(&mut ws, "f_ana_passage_fluid", 4);
    assert!(has(&ws, "f_ana_flame_fuel") && has(&ws, "f_ana_flame_air_ratio"));
    assert!(has(&ws, "f_ana_passage_total") && !has(&ws, "f_ana_passage_flow"));
    assert!(!has(&ws, "f_ana_passage_wall_warmth"));
    ws.set_field("f_ana_passage_warm_walls", FieldValue::Bool(true));
    assert!(has(&ws, "f_ana_passage_wall_warmth"));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_blade_row"));
    assert!(has(&ws, "f_ana_row_part") && has(&ws, "f_ana_passage_blades"));
    let a = ws.cx.doc.analysis().unwrap();
    // The analysis began with a Static study.
    let study = a.study(ws.current_study().unwrap()).unwrap();
    let takes = study.kind.about().loads.unwrap();
    let blows = Load::Form(Filled::usual(&BLOWING));
    assert!(takes(&blows), "a wall that blows does not go into it");
}

/// A wall blows evenly until holes are asked for; then what belongs to them is asked for, and
/// what does not is gone.
#[test]
fn holes_ask_for_what_belongs_to_them() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_passage"));
    assert!(has(&ws, "f_ana_passage_gap_cells"));
    choose(&mut ws, "f_ana_passage_fluid", 3);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_blowing_wall"));
    assert!(has(&ws, "f_ana_inlet_as") && !has(&ws, "f_ana_blow_diameter"));
    choose(&mut ws, "f_ana_blow_through", 1);
    assert!(has(&ws, "f_ana_blow_diameter") && has(&ws, "f_ana_blow_height_last"));
    assert!(has(&ws, "f_ana_inlet_mass") && !has(&ws, "f_ana_blow_from"));
    assert!(!has(&ws, "f_ana_inlet_as") && !has(&ws, "f_ana_inlet_share"));
    choose(&mut ws, "f_ana_blow_fed", 1);
    assert!(has(&ws, "f_ana_blow_from") && has(&ws, "f_ana_blow_part"));
    assert!(!has(&ws, "f_ana_inlet_mass"));
}
