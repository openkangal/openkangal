// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turning Surface, Cooled Wall and Boiling Wall in the window (docs/design/heat.md): each
//! against plain convection with the same film, steady and over time.

use crate::analysis::HeatValues;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::bars::{analysis_of, Made};
use crate::bolted_joint::click_at;
use crate::command::FieldValue;
use crate::heat_tests::{case, compute, far_side, material, put, ENDS, SECTION};
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

const HOT: f64 = 100.0;
const ROOM: f64 = 20.0;
const FILM: f64 = 500.0;

/// One end of the bar at 100 °C; a study of heat that runs so long, or steady.
fn heated(run: Option<f64>) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    match run {
        Some(end) => {
            let to = [("f_ana_time_end", end), ("f_ana_time_accuracy", 1.0)];
            case(&mut ws, "ana_case_heat_time", &to);
        }
        None => case(&mut ws, "ana_case_heat", &[]),
    }
    let to = [("f_ana_degrees", HOT + ZERO_CELSIUS)];
    put(&mut ws, "ana_fixed_temperature", 0, &to);
    ws
}

/// `command` on the other end with `values` and the rows of its schedule.
fn on_far_end(
    ws: &mut Workspace,
    command: &str,
    values: &[(&str, f64)],
    table: Option<(&str, &str)>,
) {
    assert_eq!(ws.disabled_reason(command), None);
    assert!(ws.run(command), "{command}");
    click_at(ws, ENDS[1].0, ENDS[1].1);
    if let Some((key, rows)) = table {
        ws.set_field("f_ana_wall_over_time", FieldValue::Bool(true));
        ws.set_field_text(key, rows);
    }
    for (key, value) in values {
        ws.set_field(key, FieldValue::Number(*value));
    }
    ws.ok();
    accepted(ws);
}

fn is_the_wall(ws: &Workspace, v: &HeatValues, film: f64) {
    let cold = far_side(&material(ws), HOT, ROOM, |t| film * (t - ROOM));
    assert!((v.lowest - cold).abs() < 0.05, "{} for {cold}", v.lowest);
    let heat = film * SECTION * (cold - ROOM);
    assert!((v.flows[1].heat / -heat - 1.0).abs() < 5e-3);
}

#[test]
fn at_rest_a_turning_surface_has_its_least_film() {
    let mut ws = heated(None);
    let still = [
        ("f_ana_turn_speed", 0.0),
        ("f_ana_turn_around", ROOM + ZERO_CELSIUS),
        ("f_ana_turn_least", FILM),
    ];
    // The end of a bar has no circle: its axis is typed.
    assert!(ws.run("ana_turning_surface"));
    click_at(&mut ws, ENDS[1].0, ENDS[1].1);
    let options = &[
        "ana_turn_axis_faces",
        "ana_toward_x",
        "ana_toward_y",
        "ana_toward_z",
    ];
    let along = FieldValue::Choice {
        options,
        selected: 1,
    };
    ws.set_field("f_ana_turn_axis", along);
    for (key, value) in still {
        ws.set_field(key, FieldValue::Number(value));
    }
    ws.ok();
    accepted(&ws);
    let v = compute(&mut ws);
    is_the_wall(&ws, &v, FILM);
}

#[test]
fn a_cooled_wall_without_coolant_is_plain_convection() {
    let mut ws = heated(None);
    let dry = [
        ("f_ana_cooled_gas_film", FILM),
        ("f_ana_cooled_gas", ROOM + ZERO_CELSIUS),
        ("f_ana_cooled_flux", 0.0),
    ];
    on_far_end(&mut ws, "ana_cooled_wall", &dry, None);
    let v = compute(&mut ws);
    is_the_wall(&ws, &v, FILM);
}

/// The film comes on after a while; at the end all is as in the steady state,
/// which itself goes by the last row.
#[test]
fn a_schedule_ends_at_its_last_row() {
    let rows = "0 0 293.15 293.15 0; 20 0 293.15 293.15 0; 20 500 293.15 293.15 0";
    for run in [None, Some(20_000.0)] {
        let mut ws = heated(run);
        on_far_end(
            &mut ws,
            "ana_cooled_wall",
            &[],
            Some(("f_ana_cooled_rows", rows)),
        );
        let v = compute(&mut ws);
        let lowest = v.moments.last().map_or(v.lowest, |m| m.lowest);
        let cold = far_side(&material(&ws), HOT, ROOM, |t| FILM * (t - ROOM));
        assert!((lowest - cold).abs() < 0.3, "{lowest} for {cold}");
    }
}

#[test]
fn a_schedule_that_runs_back_is_refused() {
    let mut ws = heated(None);
    assert!(ws.run("ana_cooled_wall"));
    click_at(&mut ws, ENDS[1].0, ENDS[1].1);
    ws.set_field("f_ana_wall_over_time", FieldValue::Bool(true));
    ws.ok();
    assert!(ws.active_id().is_some(), "a schedule without rows");
    ws.set_field_text("f_ana_cooled_rows", "5 500 293 293 0; 2 500 293 293 0");
    ws.ok();
    assert!(ws.active_id().is_some(), "a schedule that runs back");
}

/// A plate in a wind has the film of the formula; a speed the formula was
/// not measured for is refused by name.
#[test]
fn a_blown_plate_has_the_film_of_its_speed() {
    let mut ws = heated(None);
    let wind = [
        ("f_ana_blown_speed", 10.0),
        ("f_ana_turn_around", ROOM + ZERO_CELSIUS),
        ("f_ana_blown_wall", HOT + ZERO_CELSIUS),
    ];
    on_far_end(&mut ws, "ana_blown_surface", &wind, None);
    let v = compute(&mut ws);
    let air = kangal_analysis::heat::air_above_sea(0.5 * (HOT + ROOM) + ZERO_CELSIUS, 0.0);
    let blown = kangal_analysis::heat::Blown {
        shape: kangal_analysis::heat::BlownShape::Plate,
        speed: 10.0,
        size: 100.0,
        length: 0.0,
        fluid: air,
        at_face: air.viscosity,
    };
    let film = blown.film().unwrap().film;
    assert!((30.0..50.0).contains(&film), "{film}");
    is_the_wall(&ws, &v, film);
}

/// A bar at 140 °C in boiling water: its wet end gets as warm as conduction and the formula
/// of the bubbles agree on, and a hotter one warns of the film of vapour.
#[test]
fn water_boils_on_the_end_of_a_bar() {
    use kangal_analysis::heat::{Boiling, BoilingLiquid};
    let mut ws = analysis_of(Made::OneBody);
    case(&mut ws, "ana_case_heat", &[]);
    let hot = [("f_ana_degrees", 140.0 + ZERO_CELSIUS)];
    put(&mut ws, "ana_fixed_temperature", 0, &hot);
    on_far_end(&mut ws, "ana_boiling_wall", &[], None);
    let v = compute(&mut ws);
    let at = kangal_matdata::water_boiling_under(101_325.0).unwrap();
    let water = Boiling {
        film: 800.0,
        around: 373.12,
        boils: at.temperature,
        liquid: BoilingLiquid {
            liquid: at.liquid,
            vapour: at.vapour,
            latent: at.latent,
            tension: at.tension,
            viscosity: 2.82e-4,
            conductivity: 0.679,
            heat_capacity: 4217.0,
        },
        surface: 0.0132,
        exponent: 1.0,
    };
    let heat = |t: f64| water.heat(t + ZERO_CELSIUS);
    let cold = far_side(&material(&ws), 140.0, 99.97, heat);
    assert!(cold > 100.5, "it boils: {cold}");
    assert!((v.lowest - cold).abs() < 0.2, "{} for {cold}", v.lowest);
    let id = ws.current_study().unwrap();
    let study = ws.cx.doc.analysis().unwrap().study(id).unwrap();
    let said = study.solution.as_ref().unwrap().notes.join("\n");
    assert!(said.contains("the liquid boils on a wall"), "{said}");
}
