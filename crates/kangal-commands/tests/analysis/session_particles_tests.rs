// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bulk Flow study and Splashing study in the window
//! (docs/design/grains-and-free-surfaces.md): grains and water that come to
//! rest in a tray press on it with their weight, and a static case takes that
//! as its load.

use crate::analysis::{FormValues, Restraint, Values};
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::steel;
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::naming::SubRef;
use crate::rotor_tests::solution_of;
use crate::static_case_tests::{accepted, plane_at};
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// Outside of the tray, its wall and the depth inside, mm.
const WIDE: f64 = 60.0;
const WALL: f64 = 6.0;
const DEEP: f64 = 40.0;
const G: f64 = 9.80665;

/// A square tray, open at the top, and an analysis of it.
fn tray() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let square = |from: f64| rectangle(DVec2::splat(from), DVec2::splat(WIDE - from));
    pad(&mut ws, false, square(0.0), WALL);
    let rim = move |s: &mut crate::session::Session| {
        square(0.0)(s);
        square(WALL)(s);
    };
    pad(&mut ws, true, rim, DEEP);
    steel(&mut ws);
    analyse(&mut ws);
    ws
}

/// The five inner faces.
fn click_inside(ws: &mut Workspace) {
    let (near, far, up) = (WALL, WIDE - WALL, WALL + 0.5 * DEEP);
    for (p, n) in [
        (DVec3::new(30.0, 30.0, WALL), DVec3::Z),
        (DVec3::new(near, 30.0, up), DVec3::X),
        (DVec3::new(far, 30.0, up), DVec3::NEG_X),
        (DVec3::new(30.0, near, up), DVec3::Y),
        (DVec3::new(30.0, far, up), DVec3::NEG_Y),
    ] {
        let (body, face) = plane_at(ws, p, n);
        ws.click_sub(body, SubRef::Face(face), false);
    }
}

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

fn form(ws: &mut Workspace) -> FormValues {
    match solution_of(ws).values {
        Values::Form(v) => v,
        other => panic!("{other:?}"),
    }
}

/// The notes of Compute, before anything is computed.
fn told_before(ws: &mut Workspace) -> String {
    assert!(ws.run("ana_compute"));
    let rows = ws.list_rows("f_ana_notes").into_iter();
    let all: Vec<String> = rows.filter_map(|r| r.text).collect();
    ws.cancel();
    all.join("\n")
}

fn near(what: &str, got: f64, want: f64, within: f64) {
    assert!(
        (got / want - 1.0).abs() < within,
        "{what}: {got} for {want}"
    );
}

/// What a static case with the clamped tray gets from `row` of `case`, N.
fn carried(ws: &mut Workspace, row: &'static str, case: &str) -> f64 {
    assert!(begin_study(ws, "ana_case_static"));
    // Grains and water have no volume mesh to share.
    choose(ws, "f_ana_base", "Static.1");
    choose(ws, row, case);
    ws.ok();
    accepted(ws);
    assert!(ws.run("ana_clamp"));
    let (body, face) = plane_at(ws, DVec3::new(30.0, 30.0, 0.0), DVec3::NEG_Z);
    ws.click_sub(body, SubRef::Face(face), false);
    ws.ok();
    accepted(ws);
    let solution = solution_of(ws);
    let Values::Static(v) = solution.values else {
        panic!("a static case");
    };
    let applied = v.applied.unwrap()[2];
    assert!((applied + v.reaction[2]).abs() < 1e-3 * applied.abs());
    assert!(v.max_von_mises > 0.0);
    applied
}

/// 50 g of balls in the tray: they stay in it, and it carries them.
#[test]
fn grains_in_a_tray_press_with_their_weight() {
    const MASS: f64 = 0.05;
    let mut ws = tray();
    assert!(ws.disabled_reason("ana_grain_fill").is_some());
    assert!(begin_study(&mut ws, "ana_case_bulk_flow"));
    ws.set_field("f_ana_grain_size", FieldValue::Length(8.0));
    number(&mut ws, "f_ana_bulk_density", 2500.0);
    number(&mut ws, "f_ana_particles_time", 0.8);
    number(&mut ws, "f_ana_particles_measured", 0.5);
    number(&mut ws, "f_ana_wear_rate", 1e-4);
    ws.ok();
    accepted(&ws);
    // It holds nothing and needs grains.
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    assert!(!study.takes_restraint(&Restraint::Clamp));
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    assert!(ws.run("ana_grain_fill"));
    click_inside(&mut ws);
    let options = &["ana_grain_by_height", "ana_grain_by_mass"];
    let selected = 1;
    ws.set_field(
        "f_ana_grain_given",
        FieldValue::Choice { options, selected },
    );
    number(&mut ws, "f_ana_grain_mass", MASS);
    ws.ok();
    accepted(&ws);
    let before = told_before(&mut ws);
    assert!(before.contains("grains") && before.contains("steps"));

    let v = form(&mut ws);
    // Whole grains: up to one too few.
    near("the mass", v.numbers["inside"][0], MASS, 0.03);
    let weight = G * v.numbers["inside"][0];
    let row = &v.tables["parts"][0];
    let down = match &row[3] {
        crate::analysis::FormCell::Number(z) => -z,
        other => panic!("{other:?}"),
    };
    near("the push down", down, weight, 0.05);
    assert!(v.numbers["overlap"][0] < 5.0, "{:?}", v.numbers);
    assert!(v.numbers.contains_key("wear") && v.charts.contains_key("mass"));
    // The pictures play from moment to moment.
    assert!(ws.run("ana_results"));
    assert!(ws.preview.is_some());
    ws.cancel();
    let applied = carried(&mut ws, "f_ana_feed_mean_push", "Bulk Flow");
    near("the load handed over", -applied, down, 0.01);
}

/// Water that stands half high: nothing leaves, its weight is carried.
#[test]
fn water_in_a_tray_stays_and_presses_with_its_weight() {
    let mut ws = tray();
    assert!(begin_study(&mut ws, "ana_case_splashing"));
    ws.set_field("f_ana_parcel_size", FieldValue::Length(4.0));
    number(&mut ws, "f_ana_particles_time", 0.3);
    number(&mut ws, "f_ana_particles_measured", 0.1);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_liquid_fill"));
    click_inside(&mut ws);
    ws.ok();
    accepted(&ws);
    assert!(told_before(&mut ws).contains("parcels"));
    let v = form(&mut ws);
    // 48 mm square and 20 mm high.
    let mass = 1000.0 * 0.048 * 0.048 * 0.020;
    near("the mass", v.numbers["inside"][0], mass, 0.02);
    let highest = v.numbers["highest"][0];
    assert!(highest < WALL + DEEP, "it stays inside: {highest}");
    let crate::analysis::FormCell::Number(z) = v.tables["parts"][0][3] else {
        panic!("a number");
    };
    near("the push down", -z, G * v.numbers["inside"][0], 0.1);
    let applied = carried(&mut ws, "f_ana_feed_mean_push", "Splashing");
    near("the load handed over", applied, z, 0.01);
}

/// Damp balls in a warm tray: they take heat from it, and their blows are told.
#[test]
fn damp_grains_warm_up_on_a_warm_tray() {
    let mut ws = tray();
    assert!(begin_study(&mut ws, "ana_case_bulk_flow"));
    ws.set_field("f_ana_grain_size", FieldValue::Length(8.0));
    number(&mut ws, "f_ana_particles_time", 0.6);
    number(&mut ws, "f_ana_particles_measured", 0.1);
    let options = &["ana_grain_pull", "ana_grain_soft", "ana_grain_damp"];
    let selected = 2;
    ws.set_field("f_ana_grain_hold", FieldValue::Choice { options, selected });
    ws.set_field("f_ana_grain_heat", FieldValue::Bool(true));
    number(&mut ws, "f_ana_grain_heat_until", 600.0);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_grain_fill"));
    click_inside(&mut ws);
    number(&mut ws, "f_ana_fill_height", 60.0);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_grain_warm_wall"));
    let (body, face) = plane_at(&ws, DVec3::new(30.0, 30.0, 0.0), DVec3::NEG_Z);
    ws.click_sub(body, SubRef::Face(face), false);
    ws.ok();
    accepted(&ws);
    let v = form(&mut ws);
    let warm = v.numbers["warmth"][0];
    assert!(warm > 294.0 && warm < 373.15, "{warm} K");
    let curve = &v.charts["warmth"][0].1;
    assert!(curve.last().unwrap()[0] > 500.0);
    assert!(!v.tables["blows"].is_empty() && !v.charts["blows"].is_empty());
    assert!(v.numbers["work_off"][0].abs() < 10.0, "{:?}", v.numbers);
}
