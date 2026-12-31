// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of batteries in the window (docs/design/batteries.md): four
//! drawn cells of 18650 as a pack, their heat in a study of heat, one of them
//! that runs away; a cell from its layers and its ageing without a body.

use crate::analysis::{FormCell, FormValues, StudyForm, Values, Weight};
use crate::analysis::{BATTERY_PACK, BATTERY_SAFETY, CELL_AGEING, CELL_LAYERS};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_state::Status;
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::common::products::{circle, pad, product_of};
use crate::common::studies::{begin_study, begin_with_static_case};
use crate::heat_tests::compute;
use crate::material::{apply, builtin, Target};
use crate::network_tests::choose as choose_place;
use crate::rotor_tests::solution_of;
use crate::session::Session;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// From middle to middle; 1.4 mm lie between two cells.
const PITCH: f64 = 20.0;
const PLACES: [[f64; 2]; 4] = [[0.0, 0.0], [PITCH, 0.0], [0.0, PITCH], [PITCH, PITCH]];

fn cell(s: &mut Session) {
    pad(s, false, circle(DVec2::ZERO, 9.3), 65.2);
    let own = builtin("Lithium-ion cell").unwrap();
    apply(&mut s.cx.doc, &[Target::Part], Some(&own));
}

/// An analysis of the four cells.
fn cells() -> Workspace {
    let file = "/work/parts/Cell.kpart";
    let at = PLACES.map(|[x, y]| DVec3::new(x, y, 0.0));
    let (mut ws, _) = product_of(&[("Cell", cell)], &[file; 4], &at);
    assert!(ws.run("new_analysis"));
    begin_with_static_case(&mut ws);
    accepted(&ws);
    // For the study of heat; the others need none.
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(8.0));
    ws.ok();
    accepted(&ws);
    ws
}

fn count(ws: &mut Workspace, key: &str, value: i64) {
    let (min, max) = (0, 100_000);
    ws.set_field(key, FieldValue::Integer { value, min, max });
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

fn sum(rows: &[Vec<FormCell>], column: usize) -> f64 {
    let own = |r: &Vec<FormCell>| match &r[column] {
        FormCell::Number(v) => *v,
        FormCell::Text(_) => 0.0,
    };
    rows.iter().map(own).sum()
}

/// Every cell of 18650 of the library.
fn put_cells(ws: &mut Workspace) {
    assert!(ws.run("ana_battery_cells"));
    ws.ok();
    accepted(ws);
}

#[test]
fn a_pack_of_drawn_cells_gives_its_heat_to_a_study_of_heat() {
    let mut ws = cells();
    assert!(ws.disabled_reason("ana_battery_cells").is_some());
    assert!(begin_study(&mut ws, "ana_case_battery_pack"));
    count(&mut ws, "f_ana_battery_beside", 2);
    ws.set_field("f_ana_battery_rate", FieldValue::Number(2.0));
    ws.set_field("f_ana_battery_longest", FieldValue::Number(600.0));
    ws.ok();
    accepted(&ws);
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    put_cells(&mut ws);
    let v = solved(&mut ws, &BATTERY_PACK);
    assert!((v.numbers["lasts"][0] - 600.0).abs() < 1e-6);
    // Twice its capacity in an hour for ten minutes: a third of it.
    let left = v.numbers["left"][0];
    assert!((left - 100.0 * (1.0 - 1.0 / 3.0)).abs() < 0.01, "{left}");
    let rows = &v.tables["cells"];
    assert_eq!(rows.len(), 4);
    let heat = v.numbers["heat"][0];
    assert!((sum(rows, 3) / heat - 1.0).abs() < 1e-9);
    assert!(heat > 0.5 && heat < 20.0, "{heat} W");
    let warmest = v.numbers["warmest"][0] - ZERO_CELSIUS;
    assert!(warmest > 26.0 && warmest < 60.0, "{warmest}");
    let critical = |s: &&crate::analysis::Said| s.weight == Weight::Critical;
    assert_eq!(v.said.iter().find(critical), None);

    assert!(ws.run("ana_results"));
    choose(&mut ws, "f_ana_cases", "Battery Pack.1");
    assert_eq!(ws.list_rows("f_ana_battery_cells").len(), 4);
    assert!(ws.preview.is_some());
    ws.cancel();

    assert!(begin_study(&mut ws, "ana_case_heat"));
    // The pack has no mesh to go on with: that of the static case.
    choose(&mut ws, "f_ana_base", "Static.1");
    choose(&mut ws, "f_ana_feed_losses", "Battery Pack.1");
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_fixed_temperature"));
    for [x, y] in PLACES {
        click_at(&mut ws, DVec3::new(x, y, 0.0), -DVec3::Z);
    }
    ws.set_field("f_ana_degrees", FieldValue::Number(20.0 + ZERO_CELSIUS));
    ws.ok();
    accepted(&ws);
    let warm = compute(&mut ws);
    let [out, made] = [warm.flows[0].heat, warm.flows[1].heat];
    // The mean over time of the kept course of each cell.
    assert!((made / heat - 1.0).abs() < 0.01, "{made} of {heat} W");
    assert!((out + made).abs() < 0.01 * made, "{out} W");
}

#[test]
fn a_cell_that_runs_away_is_followed_by_the_others_or_not() {
    let mut ws = cells();
    assert!(begin_study(&mut ws, "ana_case_battery_safety"));
    ws.ok();
    accepted(&ws);
    put_cells(&mut ws);
    let v = solved(&mut ws, &BATTERY_SAFETY);
    assert_eq!(v.tables["cells"].len(), 4);
    assert_eq!(v.tables["doubt"].len(), 3);
    assert!(v.numbers["ran_away"][0] >= 1.0);
    assert!(v.numbers["passes"][0] > 0.0);
    // More heat never harms less.
    let [given, more, less] = [0, 1, 2].map(|k| sum(&v.tables["doubt"][k..=k], 3));
    assert!(less <= given && given <= more, "{less} {given} {more}");
    let test = v.said.iter().any(|s| s.text.contains("by a test"));
    assert!(test, "{:?}", v.said);
}

/// An analysis of an empty part with a study of numbers alone.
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

#[test]
fn a_cell_from_its_layers_and_its_years() {
    let mut ws = alone("ana_case_cell_layers");
    let v = solved(&mut ws, &CELL_LAYERS);
    // The published cell has 5 Ah.
    let capacity = v.numbers["capacity"][0];
    assert!((4.7..5.4).contains(&capacity), "{capacity} Ah");
    assert!(v.numbers["given"][0] < capacity);
    assert_eq!(v.tables["circuit"].len(), 21);
    assert_eq!(v.tables["circuit"][0].len(), 7);

    let mut ws = alone("ana_case_cell_ageing");
    let first = solved(&mut ws, &CELL_AGEING).numbers["left"][0];
    // By hand: 35 °C, 3.9 V at rest, a round a day of half its charge about
    // 3.7 V, ten years.
    let days = 3652.5f64;
    let rest = (7.543 * 3.9 - 23.75) * 1e6 * (-6976.0f64 / 308.15).exp() * days.powf(0.75);
    let used = 7.348e-3 * 0.033f64.powi(2) + 7.6e-4 + 4.081e-3 * 0.5;
    let left = 100.0 * (1.0 - rest - used * (2.05 * days).sqrt());
    assert!((first - left).abs() < 1e-6, "{first} % for {left} %");
    let id = ws.current_study().unwrap();
    assert!(ws.edit_study(id));
    ws.set_field(
        "f_ana_ageing_warmth",
        FieldValue::Number(20.0 + ZERO_CELSIUS),
    );
    ws.ok();
    accepted(&ws);
    let cooler = solved(&mut ws, &CELL_AGEING).numbers["left"][0];
    assert!(cooler > first, "{cooler} after {first}");
    // Another law asks for the charge instead of the voltage.
    assert!(ws.edit_study(id));
    choose_place(&mut ws, "f_ana_ageing_law", 1);
    let rows = ws.dialog().unwrap();
    assert!(rows.iter().any(|f| f.key == "f_ana_ageing_charge"));
    assert!(!rows.iter().any(|f| f.key == "f_ana_ageing_voltage"));
    ws.cancel();
}
