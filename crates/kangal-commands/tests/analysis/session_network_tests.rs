// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow Network in the window (docs/design/network.md): a cooling circuit
//! with its pump and a cooler to a second circuit of air, a hydraulic line
//! over time, and a fan with a typed curve. None of them needs a solid or a
//! material.

use crate::analysis::{FormCell, FormValues, Values, Weight, NETWORK};
use crate::analysis_state::Status;
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::rotor_tests::solution_of;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

/// An analysis of an empty part with a network that looks for `look` (its
/// place in the choice) in fluid `fluid`.
pub(super) fn network(look: usize, fluid: usize) -> Workspace {
    network_for(look, fluid, None)
}

/// The same over so many seconds.
pub(super) fn network_for(look: usize, fluid: usize, time: Option<f64>) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    assert!(ws.run("new_analysis"));
    ws.ok();
    accepted(&ws);
    assert!(begin_study(&mut ws, "ana_case_network"));
    choose(&mut ws, "f_ana_net_look", look);
    choose(&mut ws, "f_ana_net_fluid", fluid);
    if let Some(time) = time {
        ws.set_field("f_ana_net_time", FieldValue::Number(time));
    }
    ws.ok();
    accepted(&ws);
    ws
}

pub(super) fn choose(ws: &mut Workspace, key: &str, selected: usize) {
    // The place in the choice is all that is read of it.
    let options = &[];
    ws.set_field(key, FieldValue::Choice { options, selected });
}

fn count(ws: &mut Workspace, key: &str, value: i64) {
    let (min, max) = (0, 9999);
    ws.set_field(key, FieldValue::Integer { value, min, max });
}

pub(super) enum Set {
    Count(i64),
    Number(f64),
    FieldLength(f64),
    Choice(usize),
}
use Set::*;

/// Adds the component `id` with `rows` set, and a table when it has one.
pub(super) fn add(
    ws: &mut Workspace,
    id: &str,
    rows: &[(&'static str, Set)],
    table: Option<(&str, &str)>,
) {
    assert!(ws.run(id), "{id}");
    for (key, set) in rows {
        match set {
            Count(v) => count(ws, key, *v),
            Number(v) => ws.set_field(key, FieldValue::Number(*v)),
            FieldLength(v) => ws.set_field(key, FieldValue::Length(*v)),
            Choice(v) => choose(ws, key, *v),
        }
    }
    if let Some((key, text)) = table {
        ws.set_field_text(key, text);
    }
    ws.ok();
    accepted(ws);
}

fn between(from: i64, to: i64) -> [(&'static str, Set); 2] {
    [("f_ana_net_from", Count(from)), ("f_ana_net_to", Count(to))]
}

fn with(
    ends: [(&'static str, Set); 2],
    more: Vec<(&'static str, Set)>,
) -> Vec<(&'static str, Set)> {
    ends.into_iter().chain(more).collect()
}

pub(super) fn values(ws: &mut Workspace) -> FormValues {
    match solution_of(ws).values {
        Values::Form(v) => {
            assert!(v.fits(&NETWORK));
            v
        }
        other => panic!("{other:?}"),
    }
}

/// Cell `column` of the row that starts with `name`.
pub(super) fn cell(v: &FormValues, table: &str, name: &str, column: usize) -> f64 {
    let rows = v.tables[table].iter();
    let mut own = rows.filter(|r| matches!(&r[0], FormCell::Text(t) if t.starts_with(name)));
    match own.next().map(|r| &r[column]) {
        Some(FormCell::Number(n)) => *n,
        other => panic!("{table} {name} {column}: {other:?}"),
    }
}

pub(super) fn near(found: f64, known: f64, part: f64) {
    let off = (found - known).abs();
    assert!(off <= part * known.abs(), "{found} instead of {known}");
}

/// Water around 1-2-3 takes 2 kW and gives it to air that runs from 11 to
/// 12.
fn circuit(passes: Vec<(&'static str, Set)>) -> FormValues {
    let mut ws = network(0, 0);
    let status = ws.analysis_status();
    assert!(matches!(status, Some(Status::Incomplete(_))), "{status:?}");
    add(
        &mut ws,
        "ana_net_tank",
        &[
            ("f_ana_net_point", Count(3)),
            ("f_ana_net_filled", Choice(1)),
            ("f_ana_net_pressure_start", Number(0.15)),
        ],
        None,
    );
    let point = vec![
        ("f_ana_net_volume_flow", Number(1.0)),
        ("f_ana_net_head", Number(6.0)),
    ];
    add(&mut ws, "ana_net_pump", &with(between(3, 1), point), None);
    let heat = vec![
        ("f_ana_net_loss", Number(8.0)),
        ("f_ana_net_power", Number(2000.0)),
    ];
    add(&mut ws, "ana_net_heater", &with(between(1, 2), heat), None);
    let mut cooler = vec![
        ("f_ana_net_loss", Number(10.0)),
        ("f_ana_net_second_from", Count(11)),
        ("f_ana_net_second_to", Count(12)),
        ("f_ana_net_second_diameter", FieldLength(200.0)),
        ("f_ana_net_second_loss", Number(2.0)),
    ];
    cooler.extend(passes);
    add(
        &mut ws,
        "ana_net_exchanger",
        &with(between(2, 3), cooler),
        None,
    );
    add(
        &mut ws,
        "ana_net_other_fluid",
        &[
            ("f_ana_net_point", Count(11)),
            ("f_ana_net_fluid", Choice(1)),
        ],
        None,
    );
    for (point, pressure) in [(11, 0.101_425), (12, 0.101_325)] {
        let rows = [
            ("f_ana_net_point", Count(point)),
            ("f_ana_net_pressure", Number(pressure)),
        ];
        add(&mut ws, "ana_net_open_end", &rows, None);
    }
    values(&mut ws)
}

#[test]
fn a_cooling_circuit() {
    let passes = vec![("f_ana_net_conductance", Number(80.0))];
    let v = circuit(passes);
    assert_eq!(v.said[0].weight, Weight::Good, "{:?}", v.said);
    // What the heater and the pump bring in the cooler takes out.
    let pump = cell(&v, "machines", "Pump", 3);
    let passed = cell(&v, "exchangers", "Heat Exchanger", 1);
    near(passed, 2000.0 + pump, 1e-3);
    let flow = cell(&v, "flows", "Pump", 1);
    let warmer = cell(&v, "points", "Point 2", 2) - cell(&v, "points", "Point 1", 2);
    near(warmer, 2000.0 / (flow * 4182.0), 0.02);
    assert!(cell(&v, "points", "Point 2", 2) > 293.15);
    assert_eq!(v.charts["pump_curve"].len(), 2);
    assert!(!v.charts.contains_key("pressure"), "one moment only");
}

/// A cooler whose films follow the flows: what it passes is what they say at
/// the flows there are, and settled it is again all the heat.
#[test]
fn a_cooler_that_follows_its_flows() {
    let v = circuit(vec![
        ("f_ana_net_passes", Choice(1)),
        ("f_ana_net_side_film", Number(400.0)),
        ("f_ana_net_film_flow", Number(0.01)),
        ("f_ana_net_second_film", Number(100.0)),
        ("f_ana_net_second_film_flow", Number(0.3)),
        ("f_ana_net_second_film_power", Number(0.6)),
        ("f_ana_net_between", Number(0.001)),
    ]);
    let given = cell(&v, "exchanger_films", "Heat Exchanger", 2);
    near(given, 1.0 / (1.0 / 400.0 + 0.001 + 1.0 / 100.0), 1e-9);
    let now = cell(&v, "exchanger_films", "Heat Exchanger", 1);
    let water = cell(&v, "flows", "Pump", 1);
    let most = 400.0 * (water / 0.01).powf(0.8);
    assert!(now > 0.0 && now < most, "{now} W/K");
    assert!((now / given - 1.0).abs() > 0.01, "{now} W/K");
    let pump = cell(&v, "machines", "Pump", 3);
    near(
        cell(&v, "exchangers", "Heat Exchanger", 1),
        2000.0 + pump,
        1e-3,
    );
}

/// A pump sized for its point pushes water through a resistance: near its
/// duty it gives its head, and the chart shows between which lines it lies.
#[test]
fn a_pump_with_a_curve_from_its_wheel() {
    let mut ws = network(0, 0);
    let duty = vec![
        ("f_ana_net_known", Choice(2)),
        ("f_ana_net_volume_flow", Number(72.0)),
        ("f_ana_net_head", Number(30.0)),
    ];
    add(&mut ws, "ana_net_pump", &with(between(1, 2), duty), None);
    let valve = vec![("f_ana_net_loss", Number(12.0))];
    add(&mut ws, "ana_net_heater", &with(between(2, 3), valve), None);
    for point in [1, 3] {
        let rows = [("f_ana_net_point", Count(point))];
        add(&mut ws, "ana_net_open_end", &rows, None);
    }
    let v = values(&mut ws);
    let lines = &v.charts["pump_curve"];
    assert_eq!(lines.len(), 4, "curve, where it runs, and its band");
    let near_duty = |l: &[[f64; 2]]| {
        let apart = |p: &[f64; 2]| (p[0] - 72.0).abs();
        let best = l.iter().min_by(|a, b| apart(a).total_cmp(&apart(b)));
        best.unwrap()[1]
    };
    let (own, least, most) = (
        near_duty(&lines[0].1),
        near_duty(&lines[2].1),
        near_duty(&lines[3].1),
    );
    assert!((own / 30.0 - 1.0).abs() < 0.12, "{own} m");
    assert!(least < own && own < most, "{least} {own} {most}");
}

/// Oil is pressed into an accumulator, first quickly, then slowly.
#[test]
fn a_hydraulic_line_over_time() {
    let mut ws = network(2, 2);
    add(
        &mut ws,
        "ana_net_tank",
        &[
            ("f_ana_net_point", Count(2)),
            ("f_ana_net_filled", Choice(1)),
            ("f_ana_net_pressure_start", Number(12.0)),
            ("f_ana_net_empty_at", Number(10.0)),
            ("f_ana_net_exponent", Number(1.0)),
        ],
        None,
    );
    add(&mut ws, "ana_net_pipe", &between(1, 2), None);
    assert!(ws.run("ana_net_source"));
    ws.set_field("f_ana_net_over_time", FieldValue::Bool(true));
    // Without its table it is refused, and so is one that runs back.
    ws.ok();
    assert!(ws.error.is_some() && ws.active_id().is_some());
    ws.set_field_text("f_ana_net_rows_flow", "0 0.02; 5 0.02; 5 0");
    ws.ok();
    accepted(&ws);
    let v = values(&mut ws);
    // 0.1 kg into a litre of which 1/6 was full.
    let rho = 870.0 * (1.0 + 13.0 / 1400.0);
    let gas = 10.0 / 12.0;
    let known = 12.0 * gas / (gas - 0.1 / rho * 1000.0);
    near(v.numbers["largest_pressure"][0], known, 0.02);
    let flows = &v.charts["flow"];
    assert_eq!(flows.len(), 1);
    assert!(flows[0].1.len() > 100);
    assert!(flows[0].1.last().unwrap()[1].abs() < 1e-4);
}

/// A fan with the curve of its maker blows through a filter: the flow is
/// where the two meet.
#[test]
fn a_fan_with_a_typed_curve() {
    let mut ws = network(0, 1);
    for point in [1, 3] {
        let rows = [("f_ana_net_point", Count(point))];
        add(&mut ws, "ana_net_open_end", &rows, None);
    }
    let known = vec![
        ("f_ana_net_known", Choice(1)),
        ("f_ana_net_gives", Choice(1)),
        ("f_ana_net_curve_density", Number(1.2)),
    ];
    add(
        &mut ws,
        "ana_net_pump",
        &with(between(1, 2), known),
        Some((
            "f_ana_net_rows_gain",
            "0 0.0004 0\n1000 0.0003 0.6\n2000 0.0001 0.5",
        )),
    );
    let filter = vec![
        ("f_ana_net_diameter", FieldLength(200.0)),
        ("f_ana_net_loss", Number(4.0)),
        ("f_ana_net_length", FieldLength(0.0)),
    ];
    add(&mut ws, "ana_net_pipe", &with(between(2, 3), filter), None);
    let v = values(&mut ws);
    let rho = 101_325.0 / (287.05 * 293.15);
    let flow = cell(&v, "flows", "Pump", 1) / rho;
    // Pa: 300 at 1000 m³/h, 0.2 less for each further one.
    let gained = (300.0 - 0.2 * (3600.0 * flow - 1000.0)) * rho / 1.2;
    let area = std::f64::consts::PI * 0.01;
    near(0.5 * rho * 4.0 * (flow / area).powi(2), gained, 0.02);
}
