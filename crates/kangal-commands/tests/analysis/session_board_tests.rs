// SPDX-License-Identifier: AGPL-3.0-or-later
//! Circuit Board study, Board Vibration study and the table of their parts in the window
//! (docs/design/boards.md): a board of 100 by 80 by 1.6 with two parts.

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

const SIZE: DVec2 = DVec2::new(100.0, 80.0);
const THICK: f64 = 1.6;
const PARTS: &str = "U1\t50\t40\t0\ttop\t15\t15\t2\t2\t8\t5\t125\n\
                     U2\t20\t20\t0\tbottom\t6\t5\t1.5\t0.1\t30\t20\t125\n";

fn board() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(&mut ws, false, rectangle(DVec2::ZERO, SIZE), THICK);
    let own = builtin("FR-4 laminate").unwrap();
    apply(&mut ws.cx.doc, &[Target::Part], Some(&own));
    analyse(&mut ws);
    ws
}

fn case(ws: &mut Workspace, command: &str) {
    assert!(begin_study(ws, command));
    ws.ok();
    accepted(ws);
}

fn parts(ws: &mut Workspace) {
    assert!(ws.run("ana_board_parts"));
    ws.set_field_text("f_ana_board_table", PARTS);
    assert_eq!(ws.error, None);
    ws.ok();
    accepted(ws);
}

fn solved(ws: &mut Workspace) -> FormValues {
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    match &a.study(id).unwrap().solution.as_ref().unwrap().values {
        Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

fn numbers(row: &[FormCell]) -> Vec<f64> {
    let own = |c: &FormCell| match c {
        FormCell::Number(v) => *v,
        FormCell::Text(_) => f64::NAN,
    };
    row.iter().map(own).collect()
}

#[test]
fn a_board_with_its_parts_gets_warm_and_its_solder_tires() {
    let mut ws = board();
    assert!(ws.disabled_reason("ana_board_part").is_some());
    case(&mut ws, "ana_case_board");
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    parts(&mut ws);
    let v = solved(&mut ws);
    assert_eq!(v.tables["parts"].len(), 2);
    assert!((v.numbers["power"][0] - 2.1).abs() < 1e-9);
    let hot = v.numbers["hottest"][0];
    // Two watts on a board in still air: tens of kelvins, not hundreds.
    assert!(hot > 325.0 && hot < 420.0, "{hot}");
    let first = numbers(&v.tables["parts"][0]);
    assert_eq!(v.tables["parts"][0][0], "U1".to_owned().into());
    // Junction, case, board: each cooler than the one before.
    assert!(first[2] > first[5] && first[2] > first[6]);
    let ways: f64 = v.tables["ways"].iter().map(|r| numbers(r)[1]).sum();
    assert!((ways / 2.1 - 1.0).abs() < 1e-2, "{ways}");
    assert!(!v.tables.contains_key("solder"));

    // Vias and a plane under the hot part, on both sides.
    assert!(ws.run("ana_board_vias"));
    ws.set_field("f_ana_board_x", FieldValue::Length(50.0));
    ws.set_field("f_ana_board_y", FieldValue::Length(40.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_board_copper"));
    ws.ok();
    accepted(&ws);
    let cooler = solved(&mut ws).numbers["hottest"][0];
    assert!(cooler < hot - 1.0, "{cooler} after {hot}");

    assert!(ws.run("ana_results"));
    if ws.dialog().unwrap().iter().any(|f| f.key == "f_ana_cases") {
        choose(&mut ws, "f_ana_cases", "Circuit Board.1");
    }
    assert_eq!(ws.list_rows("f_ana_board_parts").len(), 2);
    assert!(ws.preview.is_some());
    ws.cancel();
}

#[test]
fn a_shaken_board_takes_the_parts_of_the_other_case() {
    let mut ws = board();
    case(&mut ws, "ana_case_board");
    parts(&mut ws);
    case(&mut ws, "ana_case_board_shaken");
    assert!(ws.run("ana_board_parts"));
    choose(&mut ws, "f_ana_cases", "Board Vibration.1");
    ws.press("f_ana_board_take");
    assert_eq!(ws.error, None);
    ws.ok();
    accepted(&ws);
    // Nothing holds it yet.
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    for (x, out) in [(0.0, -DVec3::X), (SIZE.x, DVec3::X)] {
        assert!(ws.run("ana_clamp"));
        click_at(&mut ws, DVec3::new(x, 0.5 * SIZE.y, 0.5 * THICK), out);
        ws.ok();
        accepted(&ws);
    }
    let v = solved(&mut ws);
    assert_eq!(v.tables["shaken"].len(), 2);
    // A strip clamped at both ends: 22.37 / (2 pi l^2) sqrt(D / m), with a
    // little more for the width and less for the 2 g of the parts.
    let (e, rho) = (22_000.0, 1.85e-9);
    let strip = 22.37 / (2.0 * std::f64::consts::PI * SIZE.x * SIZE.x)
        * (e * THICK * THICK / (12.0 * rho)).sqrt();
    let f = v.numbers["lowest"][0];
    assert!((0.85..1.05).contains(&(f / strip)), "{f} for {strip}");
    assert!(v.numbers["used"][0] > 0.0 && v.numbers["hours"][0] > 0.0);
    let motions = &v.tables["motions"];
    assert_eq!(motions.len(), 8);
}

fn clamped_ends(ws: &mut Workspace) {
    for (x, out) in [(0.0, -DVec3::X), (SIZE.x, DVec3::X)] {
        assert!(ws.run("ana_clamp"));
        click_at(ws, DVec3::new(x, 0.5 * SIZE.y, 0.5 * THICK), out);
        ws.ok();
        accepted(ws);
    }
}

/// Two kinds of events, a course and plated holes wear the board together.
#[test]
fn a_board_lives_through_the_events_of_its_years() {
    let mut ws = board();
    assert!(begin_study(&mut ws, "ana_case_board"));
    ws.set_field("f_ana_board_life", FieldValue::Bool(true));
    choose(&mut ws, "f_ana_board_cycle", "one of the events of a year");
    ws.set_field("f_ana_board_holes", FieldValue::Bool(true));
    choose(&mut ws, "f_ana_board_course", "a table");
    ws.set_field_text("f_ana_course_board", "0 10; 8 10; 9 45; 16 45; 24 10");
    assert_eq!(ws.error, None);
    ws.set_field("f_ana_board_course_times", FieldValue::Number(200.0));
    ws.ok();
    accepted(&ws);
    parts(&mut ws);
    assert!(ws.run("ana_board_vias"));
    ws.set_field("f_ana_board_x", FieldValue::Length(50.0));
    ws.set_field("f_ana_board_y", FieldValue::Length(40.0));
    ws.ok();
    accepted(&ws);
    for what in ["switched on and off", "all of it cold and hot"] {
        assert!(ws.run("ana_board_event"));
        choose(&mut ws, "f_ana_board_event_is", what);
        ws.ok();
        accepted(&ws);
    }
    let v = solved(&mut ws);
    // U2 is held by leads or balls as usual: two joints and one group of
    // holes, three events each.
    assert_eq!(v.tables["lasts"].len(), 3);
    assert_eq!(v.tables["events"].len(), 9);
    let years = ["years_one", "years_ten", "years_half"].map(|id| v.numbers[id][0]);
    assert!(years[0] > 0.0 && years[0] < years[1] && years[1] < years[2]);
    // The whole board fails no later than its weakest place.
    let weakest = numbers(&v.tables["lasts"][0])[3];
    assert!(years[0] <= weakest * (1.0 + 1e-9), "{years:?} {weakest}");
    let line = &v.charts["failures"][0].1;
    assert!(line.windows(2).all(|w| w[0][1] <= w[1][1]));
    let used: Vec<f64> = v.tables["used"].iter().map(|r| numbers(r)[2]).collect();
    assert_eq!(used.len(), 5);
    assert!(used.windows(2).all(|w| w[0] >= w[1]), "{used:?}");
}

/// The same mean power in pulses: the junction gets warmer, the board does not.
#[test]
fn a_part_in_pulses_gets_warmer_than_its_mean_power_says() {
    let run = |power: f64, pulses: bool| {
        let mut ws = board();
        case(&mut ws, "ana_case_board");
        assert!(ws.run("ana_board_part"));
        ws.set_field("f_ana_board_x", FieldValue::Length(50.0));
        ws.set_field("f_ana_board_y", FieldValue::Length(40.0));
        ws.set_field("f_ana_board_power", FieldValue::Number(power));
        if pulses {
            choose(&mut ws, "f_ana_board_runs", "in pulses");
        }
        ws.ok();
        accepted(&ws);
        solved(&mut ws)
    };
    // On for 1 s of every 10 s.
    let (mean, pulsed) = (run(0.5, false), run(5.0, true));
    let hot = |v: &FormValues| v.numbers["hottest"][0];
    assert!(hot(&pulsed) > hot(&mean) + 1.0);
    let [a, b] = [&mean, &pulsed].map(|v| v.numbers["power"][0]);
    assert!((a / b - 1.0).abs() < 1e-9);
    let line = &pulsed.charts["pulses"][0].1;
    let top = line.iter().map(|p| p[1]).fold(0.0, f64::max);
    assert!((top - hot(&pulsed)).abs() < 1e-9);
}

#[test]
fn a_board_bears_a_blow_and_a_needle() {
    let mut ws = board();
    case(&mut ws, "ana_case_board");
    parts(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_board_shaken"));
    choose(
        &mut ws,
        "f_ana_board_shaking",
        "once, by a blow of half a sine",
    );
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_board_parts"));
    choose(&mut ws, "f_ana_cases", "Board Vibration.1");
    ws.press("f_ana_board_take");
    ws.ok();
    accepted(&ws);
    clamped_ends(&mut ws);
    let v = solved(&mut ws);
    assert_eq!(v.tables["struck"].len(), 2);
    assert!(!v.tables.contains_key("shaken") && !v.numbers.contains_key("hours"));
    assert!(v.numbers["used"][0] > 0.0);

    case(&mut ws, "ana_case_board_pressed");
    assert!(ws.run("ana_board_parts"));
    choose(&mut ws, "f_ana_cases", "Board Bending.1");
    ws.press("f_ana_board_take");
    ws.ok();
    accepted(&ws);
    clamped_ends(&mut ws);
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    assert!(ws.run("ana_board_needle"));
    ws.set_field("f_ana_board_needle_x", FieldValue::Length(50.0));
    ws.set_field("f_ana_board_needle_y", FieldValue::Length(40.0));
    ws.set_field("f_ana_board_needle_force", FieldValue::Number(10.0));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    // A strip clamped at both ends: F l^3 / (192 E I), and more beside the
    // middle, for the force does not reach the whole width at once.
    let strip = 10.0 * SIZE.x.powi(3) / (192.0 * 22_000.0 * SIZE.y * THICK.powi(3) / 12.0);
    let bent = v.numbers["bent"][0] / strip;
    assert!((0.95..1.6).contains(&bent), "{bent}");
    assert_eq!(v.tables["bent"].len(), 2);
    assert!((v.numbers["pressed"][0] - 10.0).abs() < 1e-9);
}
