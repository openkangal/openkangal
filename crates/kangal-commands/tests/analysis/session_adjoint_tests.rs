// SPDX-License-Identifier: AGPL-3.0-or-later
//! Adjoint in the window (docs/design/adjoint.md). With the one result every
//! study has, the mass, what the table says of a parameter is held against
//! the volumes of parts made with other values, and the map against the hump
//! it stands for. A static case is held against beam theory here, and against
//! differences beside its engine.

use crate::analysis::{FieldId, FormCell, FormValues, Values, ADJOINT};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_state::Status;
use crate::bars::{analyse, analysis_of, clamp, push_down, Made};
use crate::bolted_joint::steel;
use crate::command::FieldValue;
use crate::common::plates::{field, pad_of};
use crate::common::studies::begin_study;
use crate::heat_tests::{bar_that_cannot_grow, case, put, stress_of_warmth};
use crate::i18n::Lang;
use crate::material_axes_tests::{pull, strip};
use crate::static_case_tests::accepted;
use crate::workspace::design_trial::{DesignChange, DesignTrial};
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// The places in the list of results.
const STRESS: usize = 0;
const DISPLACEMENT: usize = 1;
const MASS: usize = 3;
const HIGHEST_TEMPERATURE: usize = 4;
const FREQUENCY: usize = 6;

/// Compute on the current study.
fn compute(ws: &mut Workspace) {
    assert!(ws.run("ana_compute"));
    ws.ok();
    if ws.active_id().is_some() {
        ws.cancel();
    }
}

fn choose(ws: &mut Workspace, key: &'static str, selected: usize) {
    let FieldValue::Choice { options, .. } = field(ws, key) else {
        panic!("{key} is no choice");
    };
    ws.set_field(key, FieldValue::Choice { options, selected });
}

/// An adjoint of the current study, which is computed, for result `n`.
fn adjoint(ws: &mut Workspace, n: usize) {
    compute(ws);
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let solved = ws.current_study().unwrap();
    let solved = ws.cx.doc.analysis().unwrap().study(solved).unwrap();
    let solved = solved.name.clone();
    assert!(begin_study(ws, "ana_case_adjoint"));
    // With several studies the dialog leaves the choice to the user.
    let of = "f_ana_feed_solved";
    let rows = ws.list_rows(of);
    let row = rows.iter().position(|r| r.text.as_ref() == Some(&solved));
    let selected = Some(row.expect("the study is in the list"));
    let rows = rows.len();
    ws.set_field(of, FieldValue::List { rows, selected });
    choose(ws, "f_ana_adjoint_result", n);
    ws.ok();
    accepted(ws);
    compute(ws);
}

/// The adjoint again with the settings `with`.
fn edited(ws: &mut Workspace, with: &[(&'static str, FieldValue)]) {
    let id = ws.current_study().unwrap();
    ws.click_empty();
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"), "{:?}", ws.error);
    for (key, value) in with {
        ws.set_field(key, value.clone());
    }
    ws.ok();
    accepted(ws);
    compute(ws);
}

fn values(ws: &Workspace) -> FormValues {
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    match &study.solution.as_ref().unwrap().values {
        Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

fn number(cell: &FormCell) -> f64 {
    match cell {
        FormCell::Number(v) => *v,
        FormCell::Text(t) => panic!("{t} is no number"),
    }
}

/// The row of the height of the bar. The second limit of its pad, which is 0,
/// has a row too, and may stand before it.
fn height(v: &FormValues) -> &Vec<FormCell> {
    let is_height = |r: &&Vec<FormCell>| r[0] == FormCell::Text("Pad.1\\FirstLimit\\Length".into());
    v.tables["parameters"].iter().find(is_height).unwrap()
}

/// The volume of the design with a parameter at `value`, mm³.
fn volume(trial: &mut DesignTrial, change: DesignChange) -> f64 {
    let source = trial.with(&[change], Lang::default()).unwrap();
    let shown = source.solids().next().unwrap().feature;
    source.volume(shown).unwrap()
}

/// Every row of the table against central differences of the volume; how many
/// there are.
fn check_rows(ws: &Workspace, v: &FormValues) -> usize {
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let shown = source.solids().next().unwrap().feature;
    let density = v.numbers["result"][0] / source.volume(shown).unwrap();
    let mut trial = DesignTrial::of(source).unwrap();
    let rows = &v.tables["parameters"];
    for (document, row) in source.free_params() {
        let own = |r: &&Vec<FormCell>| r[0] == FormCell::Text(row.name.clone());
        let Some(told) = rows.iter().find(own).map(|r| number(&r[2])) else {
            continue;
        };
        let mut at = |value: f64| {
            let change = DesignChange {
                document: document.meta.id.clone(),
                parameter: row.target.clone(),
                value,
            };
            volume(&mut trial, change)
        };
        // Three steps, so that neither the step nor the shape decides.
        let slopes = [0.2, 0.1, 0.05].map(|h| {
            let far = [at(row.value + h), at(row.value - h)];
            density * (far[0] - far[1]) / (2.0 * h)
        });
        let whole = v.numbers["result"][0] / row.value.abs().max(1.0);
        for slope in slopes {
            let off = (told - slope).abs();
            assert!(off < 0.03 * whole, "{}: {told} and {slope}", row.name);
        }
    }
    rows.len()
}

#[test]
fn the_mass_of_a_bar_follows_its_height() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    adjoint(&mut ws, MASS);
    let v = values(&ws);
    // 120 by 20 by 10 of steel, about 7.85 g/cm³.
    let mass = v.numbers["result"][0];
    assert!((mass / 188.4 - 1.0).abs() < 0.02, "{mass}");
    assert!(check_rows(&ws, &v) >= 1);
    let height = height(&v);
    assert!((number(&height[2]) / (mass / 10.0) - 1.0).abs() < 1e-3);
    assert!((number(&height[4]) / (mass / 100.0) - 1.0).abs() < 1e-3);
    // Less mass is asked for: a lower bar.
    assert_eq!(height[6], FormCell::Text("smaller".into()));

    // In the middle of the upper side a hump of 1 mm weighs a third of the
    // circle it covers.
    let study = ws.current_study().unwrap();
    let stamp = {
        let a = ws.cx.doc.analysis().unwrap();
        a.study(study)
            .unwrap()
            .solution
            .as_ref()
            .unwrap()
            .stamp
            .clone()
    };
    let fields = ws.cx.analysis.fields(study, &stamp).unwrap();
    let change = fields.steps[0].form(FieldId(ADJOINT.fields[0])).unwrap();
    let way = fields.steps[0].form(FieldId(ADJOINT.fields[2])).unwrap();
    let middle = DVec3::new(60.0, 10.0, 10.0);
    let far = |n: &usize| (fields.skin.nodes[*n] - middle).length();
    let near = (0..fields.skin.nodes.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
    let near = near.unwrap();
    let radius = v.numbers["radius"][0];
    let hump = mass / 24_000.0 * PI * radius * radius / 3.0;
    let seen = change.sizes[near];
    assert!((seen / hump - 1.0).abs() < 0.15, "{seen} for {hump}");
    // The arrows go in there.
    assert!(way.along[near].z < 0.0);
}

/// Curved faces move square to themselves, whatever moves them.
#[test]
fn the_mass_of_a_bored_block_follows_every_dimension() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad_of(
        &mut ws,
        30.0,
        20.0,
        10.0,
        Some((DVec2::new(12.0, 10.0), 6.0)),
    );
    steel(&mut ws);
    analyse(&mut ws);
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(2.0));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    assert!(ws.run("ana_pressure"));
    crate::bolted_joint::click_at(&mut ws, DVec3::new(30.0, 10.0, 5.0), DVec3::X);
    ws.set_field("f_ana_pressure", FieldValue::Number(1.0));
    ws.ok();
    accepted(&ws);
    adjoint(&mut ws, MASS);
    assert!(check_rows(&ws, &values(&ws)) >= 1);
}

#[test]
fn a_result_no_engine_follows_is_refused_by_name() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_frequency"));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    adjoint(&mut ws, STRESS);
    let Some(Status::Failed(why)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert!(
        why.contains("Natural Frequencies") && why.contains("largest stress"),
        "{why}"
    );
}

/// A strip pulled askew to its grain gets longer by as much less as it is higher;
/// it shears too, and becomes thinner by the same whatever its height.
#[test]
fn a_body_with_axes_of_its_material_follows_its_height() {
    let mut ws = strip("Douglas fir", Some(30.0));
    pull(&mut ws);
    adjoint(&mut ws, DISPLACEMENT);
    let v = values(&ws);
    let told = number(&height(&v)[2]) * 10.0 / v.numbers["result"][0];
    assert!((told + 1.0).abs() < 0.04, "{told}");
}

/// The deflection of a bar goes with the third power of its height: the table
/// has it without a second solution.
#[test]
pub(crate) fn the_deflection_of_a_bar_follows_its_height() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    adjoint(&mut ws, DISPLACEMENT);
    let v = values(&ws);
    let a = ws.cx.doc.analysis().unwrap();
    let solved = a.studies[0].solution.as_ref().unwrap();
    let Values::Static(bent) = &solved.values else {
        panic!("{:?}", solved.values);
    };
    let down = v.numbers["result"][0];
    assert!((down / bent.max_displacement - 1.0).abs() < 1e-6, "{down}");
    let height = height(&v);
    // 10 mm high.
    let told = number(&height[2]) * 10.0 / down;
    assert!((told / -3.0 - 1.0).abs() < 0.06, "{told}");
    assert_eq!(height[6], FormCell::Text("larger".into()));
}

/// The deflection falls with the third power of the height, the mass grows with it: with a
/// weight of three times the one over the other the sum stands still. With the mass held the
/// deflection is told as it is, and less of its change is left.
#[test]
fn a_second_result_is_added_or_held() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    adjoint(&mut ws, DISPLACEMENT);
    let alone = values(&ws);
    let down = alone.numbers["result"][0];
    let alone = number(&height(&alone)[2]);

    choose_beside(&mut ws, 2, Some(1.0));
    let v = values(&ws);
    // The value is the sum: what is more is the mass, 24 cm³ of steel.
    let mass = v.numbers["result"][0] - down;
    assert!((mass / 188.4 - 1.0).abs() < 0.02, "{mass}");
    let sum = number(&height(&v)[2]);
    assert!(((sum - alone) / (mass / 10.0) - 1.0).abs() < 1e-3, "{sum}");

    choose_beside(&mut ws, 2, Some(3.0 * down / mass));
    let still = number(&height(&values(&ws))[2]);
    assert!((still / alone).abs() < 0.06, "{still} of {alone}");

    choose_beside(&mut ws, 1, None);
    let v = values(&ws);
    assert!((v.numbers["result"][0] / down - 1.0).abs() < 1e-9);
    assert!(number(&height(&v)[2]).abs() < alone.abs());
}

/// The adjoint again with a second result, the mass: held, or added with a weight.
fn choose_beside(ws: &mut Workspace, how: usize, weight: Option<f64>) {
    let id = ws.current_study().unwrap();
    ws.click_empty();
    ws.click(crate::analysis::item(id), false);
    assert!(ws.run("ana_edit"), "{:?}", ws.error);
    choose(ws, "f_ana_adjoint_beside", how);
    if let Some(weight) = weight {
        ws.set_field("f_ana_adjoint_weight", FieldValue::Number(weight));
    }
    ws.ok();
    accepted(ws);
    compute(ws);
}

/// It bends the low way first, and that goes with the height.
#[test]
fn the_frequency_of_a_bar_follows_its_height() {
    let mut ws = analysis_of(Made::OneBody);
    assert!(begin_study(&mut ws, "ana_case_frequency"));
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    adjoint(&mut ws, FREQUENCY);
    let v = values(&ws);
    let told = number(&height(&v)[2]) * 10.0 / v.numbers["result"][0];
    assert!((told - 1.0).abs() < 0.05, "{told}");
}

/// Heat through a bar warms its end by as much more as the bar is lower.
#[test]
fn the_highest_temperature_of_a_bar_follows_its_height() {
    let mut ws = analysis_of(Made::OneBody);
    case(&mut ws, "ana_case_heat", &[]);
    let to = [("f_ana_degrees", 20.0 + ZERO_CELSIUS)];
    put(&mut ws, "ana_fixed_temperature", 0, &to);
    put(&mut ws, "ana_heat_flow", 1, &[("f_ana_heat_flow", 1.0)]);
    adjoint(&mut ws, HIGHEST_TEMPERATURE);
    let v = values(&ws);
    let rise = v.numbers["result"][0] - 20.0;
    let told = number(&height(&v)[2]) * 10.0 / rise;
    // The conductivity changes a little with the temperature.
    assert!((told + 1.0).abs() < 0.05, "{told}");
}

/// The temperatures of a study of heat go along: evenly warm, a bar that
/// cannot grow has its stress whatever its height.
#[test]
fn a_warm_static_case_is_followed_with_its_heat() {
    let mut ws = bar_that_cannot_grow(Made::OneBody, true);
    let want = stress_of_warmth(&ws);
    adjoint(&mut ws, STRESS);
    let v = values(&ws);
    let stress = v.numbers["result"][0];
    assert!((stress / want - 1.0).abs() < 0.005, "{stress} for {want}");
    let told = number(&height(&v)[2]) * 10.0 / stress;
    assert!(told.abs() < 0.02, "{told}");
}

/// What is told of the height is held against bars that are really computed,
/// and the loads and the material are tried; then the deflection is weighed
/// against the mass.
#[test]
fn the_numbers_are_checked_and_weighed() {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    push_down(&mut ws, 100.0);
    adjoint(&mut ws, DISPLACEMENT);
    let one = FieldValue::Integer {
        value: 1,
        min: 0,
        max: 50,
    };
    let with = [
        ("f_ana_adjoint_checked", one),
        ("f_ana_adjoint_others", FieldValue::Bool(true)),
    ];
    edited(&mut ws, &with);
    let v = values(&ws);
    let down = v.numbers["result"][0];
    let row = &v.tables["checked"][0];
    println!("{row:?} {:?}", v.tables["others"]);
    assert_eq!(row[6], FormCell::Text("agrees".into()));
    // With 1 % more force 1 % more, with 1 % more stiffness 1 % less.
    let others = &v.tables["others"];
    let of = |part: &str| {
        let own = |r: &&Vec<FormCell>| matches!(&r[0], FormCell::Text(t) if t.contains(part));
        number(&others.iter().find(own).unwrap()[2]) / (0.01 * down)
    };
    assert!((of("Force") - 1.0).abs() < 1e-3);
    assert!((of("Young") + 1.0).abs() < 1e-3);
    // The tolerance of 10 mm is 0.2 mm; what it changes stands beside it.
    let height = height(&v);
    assert_eq!(height[8], FormCell::Text("±0.2 mm".into()));
    let within = 0.2 * number(&height[2]).abs();
    assert!((number(&height[9]) - within).abs() < 1e-9 * within);

    let first = ws.current_study().unwrap();
    let solved = ws.cx.doc.analysis().unwrap().studies[0].id;
    ws.click_empty();
    ws.click(crate::analysis::item(solved), false);
    adjoint(&mut ws, MASS);
    let second = ws.current_study().unwrap();
    assert!(begin_study(&mut ws, "ana_case_weigh"));
    for (key, id) in [
        ("f_ana_feed_weighed_1", first),
        ("f_ana_feed_weighed_2", second),
    ] {
        let name = ws
            .cx
            .doc
            .analysis()
            .unwrap()
            .study(id)
            .unwrap()
            .name
            .clone();
        let rows = ws.list_rows(key);
        let row = rows.iter().position(|r| r.text.as_ref() == Some(&name));
        let rows = rows.len();
        let selected = Some(row.expect("the adjoint is in the list"));
        ws.set_field(key, FieldValue::List { rows, selected });
    }
    ws.ok();
    accepted(&ws);
    compute(&mut ws);
    let v = values(&ws);
    let rows = &v.tables["together"];
    let own = |r: &&Vec<FormCell>| r[0] == FormCell::Text("Pad.1\\FirstLimit\\Length".into());
    let row = rows.iter().find(own).unwrap();
    // 3 % less deflection for 1 % more mass.
    assert!((number(&row[4]) + 2.0).abs() < 0.25, "{row:?}");
    assert_ne!(row[2], FormCell::Text("-".into()));
    assert_ne!(row[3], FormCell::Text("-".into()));
}
