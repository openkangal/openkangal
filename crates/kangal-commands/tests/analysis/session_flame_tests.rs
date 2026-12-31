// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flame study in the window (docs/design/burning.md).

use crate::analysis::{FormCell, FormValues, Weight};
use crate::bars::{analysis_of, Made};
use crate::bladed_wheel_tests::{change, solved};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;

fn number(v: &FormValues, id: &str) -> f64 {
    v.numbers[id][0]
}

fn choice(selected: usize) -> FieldValue {
    let options: &'static [&'static str] = &[];
    FieldValue::Choice { options, selected }
}

fn burning() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_flame"));
    ws.ok();
    accepted(&ws);
    ws
}

/// A gas burner of 10 kW with a fifth more air than it needs.
#[test]
fn a_gas_burner_is_worked_out() {
    let mut ws = burning();
    let v = solved(&mut ws);
    let hot = number(&v, "temperature");
    // 2224 K with just enough air (docs/design/burning.md), and a fifth more to warm.
    assert!((1950.0..2100.0).contains(&hot), "{hot}");
    assert!(number(&v, "whole") > hot);
    // 10 kW over 50.03 MJ/kg, and 17.2 kg of air for each of fuel.
    let fuel = number(&v, "fuel_rate");
    assert!((fuel / 1.999e-4 - 1.0).abs() < 2e-3, "{fuel}");
    assert!((number(&v, "air_rate") / fuel / (1.2 * 17.2) - 1.0).abs() < 0.01);
    let smoke = &v.tables["smoke"];
    assert_eq!(smoke[0][0], FormCell::Text("N2".to_owned()));
    assert!(v.charts.contains_key("over_air"));
    assert!(!v.numbers.contains_key("speed"));
    // Too little air is said first and loudest.
    change(&mut ws, "f_ana_flame_air_ratio", FieldValue::Number(0.7));
    let v = solved(&mut ws);
    assert_eq!(v.said[0].weight, Weight::Critical);
    assert!(number(&v, "monoxide") > 1e4);
}

/// What needs rates is asked for only where they are known.
#[test]
fn rates_are_asked_for_where_they_are_known() {
    let mut ws = burning();
    let id = ws.current_study().unwrap();
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"));
    let has = |ws: &Workspace, key| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(has(&ws, "f_ana_flame_stirred") && !has(&ws, "f_ana_flame_stay"));
    ws.set_field("f_ana_flame_stirred", FieldValue::Bool(true));
    assert!(has(&ws, "f_ana_flame_stay") && has(&ws, "f_ana_flame_steps"));
    ws.set_field("f_ana_flame_fuel", choice(2));
    assert!(!has(&ws, "f_ana_flame_stirred") && !has(&ws, "f_ana_flame_stay"));
    ws.set_field("f_ana_flame_fuel", choice(1));
    assert!(has(&ws, "f_ana_flame_stay") && !has(&ws, "f_ana_flame_steps"));
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    assert!(number(&v, "shortest_stay") < 0.01);
    assert!(number(&v, "burnt") > 90.0);
}

/// The speed has a rate of its own, for all fuels, and the words tell whether it was
/// measured where the case is.
#[test]
fn a_flat_flame_runs_as_fast_as_measured() {
    let mut ws = burning();
    change(&mut ws, "f_ana_flame_fuel", choice(1));
    change(&mut ws, "f_ana_flame_air_ratio", FieldValue::Number(1.0));
    change(&mut ws, "f_ana_flame_front", FieldValue::Bool(true));
    let said = |v: &FormValues, words: &str| {
        let own = v.said.iter().find(|s| s.text.contains(words));
        own.map(|s| s.weight)
    };
    // Propane in air of 298 K: 0.407 m/s (docs/design/burning.md).
    let v = solved(&mut ws);
    let speed = number(&v, "speed");
    assert!((speed / 407.0 - 1.0).abs() < 0.02, "{speed} mm/s");
    assert_eq!(said(&v, "set to measured flames"), Some(Weight::Note));
    // Kerosene is no vapour at 25 degrees: nothing was measured there.
    change(&mut ws, "f_ana_flame_fuel", choice(3));
    let v = solved(&mut ws);
    assert!(number(&v, "speed") > 0.0);
    assert_eq!(said(&v, "set to measured flames"), Some(Weight::Warning));
}

/// The heats of four gases that hardly differ, in the columns of such files.
fn small_scheme(rate: &str) -> String {
    let gas = |name: &str, atoms: &str, formed: f64| {
        let row = |v: [f64; 5], n: usize| {
            let all: String = v.iter().map(|v| format!("{v:15.8E}")).collect();
            format!("{all:<79}{n}\n")
        };
        format!(
            "{name:<24}{atoms:<20}G{:10.3}{:10.3}{:8.2}{:6}1\n{}{}{}",
            200.0,
            6000.0,
            1000.0,
            "",
            row([4.5, 0.0, 0.0, 0.0, 0.0], 2),
            row([formed, 5.0, 4.5, 0.0, 0.0], 3),
            row([0.0, 0.0, formed, 5.0, 0.0], 4),
        )
    };
    let gases = [
        gas("CH4", "C   1H   4", -10_000.0),
        gas("O2", "O   2", -1300.0),
        gas("N2", "N   2", -1300.0),
        gas("CO2", "C   1O   2", -48_500.0),
        gas("H2O", "H   2O   1", -30_300.0),
    ];
    format!(
        "ELEMENTS C H O N END\nSPECIES CH4 O2 N2 CO2 H2O END\nTHERMO\n{}END\nREACTIONS\n\
         CH4+2O2=>CO2+2H2O {rate}\nEND\n",
        gases.concat()
    )
}

/// The steps of a file: asked for with their file alone, refused with the line of a fault, and
/// kept in the study.
#[test]
fn a_flame_burns_by_the_steps_of_a_file() {
    let mut ws = burning();
    let id = ws.current_study().unwrap();
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"));
    let has = |ws: &Workspace, key| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(!has(&ws, "f_ana_scheme_file"));
    ws.set_field("f_ana_flame_by_scheme", FieldValue::Bool(true));
    for key in [
        "f_ana_flame_ignites",
        "f_ana_flame_chain",
        "f_ana_flame_nitric",
    ] {
        ws.set_field(key, FieldValue::Bool(true));
    }
    assert!(has(&ws, "f_ana_scheme_file") && has(&ws, "f_ana_flame_within"));
    ws.set_field("f_ana_flame_within", FieldValue::Number(100.0));
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_scheme_missing"));
    // A number too few.
    ws.text_file(
        "f_ana_scheme",
        "C:/files/one.dat",
        &small_scheme("1.0E22 0.0"),
    );
    assert!(ws
        .field_text("f_ana_scheme_problem")
        .contains("three numbers"));
    ws.ok();
    assert_eq!(ws.error, Some("err_ana_scheme"));
    let steps = small_scheme("1.0E22 0.0 40000.0");
    ws.text_file("f_ana_scheme", "C:/files/one.dat", &steps);
    assert!(!has(&ws, "f_ana_scheme_problem"));
    let said = ws.field_text("f_ana_scheme");
    assert!(said.contains("one.dat") && said.contains('5'), "{said}");
    ws.ok();
    accepted(&ws);
    // Cold gas of this kind stays as it is.
    let v = solved(&mut ws);
    assert!(!v.numbers.contains_key("ignition"));
    let vessels = &v.tables["vessels"];
    assert_eq!(vessels.len(), 3);
    let FormCell::Number(hot) = vessels[0][1] else {
        panic!("{vessels:?}")
    };
    assert!(hot > 1500.0, "{hot}");
    assert!(number(&v, "nitric") > 0.0 && number(&v, "nitric") < number(&v, "nitric_most"));
    // As hot as behind a compressor it burns.
    change(
        &mut ws,
        "f_ana_flame_air_temperature",
        FieldValue::Number(1200.0),
    );
    let v = solved(&mut ws);
    assert!(number(&v, "ignition") > 0.0);
    assert!(v.charts.contains_key("gases_igniting"));
    let a = ws.cx.doc.analysis().unwrap();
    assert_eq!(a.study(id).unwrap().scheme.as_ref().unwrap().text, steps);
}
