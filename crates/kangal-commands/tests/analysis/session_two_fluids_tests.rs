// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free Surface study and Cavitation study in the window (docs/design/flow-two-fluids.md).

use crate::analysis::{FormCell, FormValues, Values};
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

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

fn form(ws: &mut Workspace) -> FormValues {
    match solution_of(ws).values {
        Values::Form(v) => v,
        other => panic!("{other:?}"),
    }
}

fn near(what: &str, got: f64, want: f64, within: f64) {
    assert!(
        (got / want - 1.0).abs() < within,
        "{what}: {got} for {want}"
    );
}

/// Water stands in an open tray: it keeps its height, the tray carries it, and a Static study
/// takes that as its load.
#[test]
fn water_in_a_tray_stands_and_weighs() {
    let mut ws = tray();
    assert!(ws.disabled_reason("ana_free_inlet").is_some());
    assert!(begin_study(&mut ws, "ana_case_free_surface"));
    number(&mut ws, "f_ana_particles_time", 0.02);
    ws.set_field(
        "f_ana_particles_pictures",
        FieldValue::Integer {
            value: 4,
            min: 2,
            max: 400,
        },
    );
    // The walls lie between cells of this size. Cells of 4 mm cut the edges of the room off,
    // and half a percent of the water is missing.
    ws.set_field("f_ana_cell_size", FieldValue::Length(2.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_free_opening"));
    let top = DVec3::new(0.5 * WALL, 0.5 * WIDE, WALL + DEEP);
    let (body, face) = plane_at(&ws, top, DVec3::Z);
    ws.click_sub(body, SubRef::Face(face), false);
    ws.ok();
    accepted(&ws);
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
    // What it costs is told before it starts.
    assert!(ws.run("ana_compute"));
    let rows = ws.list_rows("f_ana_notes").into_iter();
    let told: Vec<String> = rows.filter_map(|r| r.text).collect();
    let told = told.join("\n");
    assert!(told.contains("cells") && told.contains("steps"), "{told}");
    ws.cancel();

    let v = form(&mut ws);
    let side = 1e-3 * (WIDE - 2.0 * WALL);
    let mass = 998.0 * side * side * 0.5e-3 * DEEP;
    near("the mass", v.numbers["inside"][0], mass, 1e-6);
    near("the height", v.numbers["highest"][0], 0.5 * DEEP, 1e-6);
    assert!(v.numbers["fastest"][0] < 0.1, "{:?}", v.numbers["fastest"]);
    let FormCell::Number(z) = v.tables["parts"][0][3] else {
        panic!("a number");
    };
    // The gas has its weight too.
    let whole = mass * (1.0 + 1.2 / 998.0);
    // 0.12 % short at the end of the run: within the half per cent that
    // docs/KNOWN-FAULTS.md tells of free surfaces.
    near("the push down", -z, G * whole, 5e-3);
    let study = ws.cx.doc.analysis().unwrap();
    let case = study.study(ws.current_study().unwrap()).unwrap();
    let name = case.name.clone();

    assert!(begin_study(&mut ws, "ana_case_static"));
    choose(&mut ws, "f_ana_base", "Static.1");
    choose(&mut ws, "f_ana_feed_flow_push", &name);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_clamp"));
    let (body, face) = plane_at(&ws, DVec3::new(30.0, 30.0, 0.0), DVec3::NEG_Z);
    ws.click_sub(body, SubRef::Face(face), false);
    ws.ok();
    accepted(&ws);
    let Values::Static(v) = solution_of(&mut ws).values else {
        panic!("a static case");
    };
    near("what it carries", -v.applied.unwrap()[2], G * whole, 1e-3);
}

/// A closed vessel, half full: its air is a pocket. A new study lets it press back.
#[test]
fn air_in_a_closed_vessel_is_told_as_shut_in() {
    let mut ws = tray();
    assert!(begin_study(&mut ws, "ana_case_free_surface"));
    number(&mut ws, "f_ana_particles_time", 0.02);
    ws.set_field("f_ana_cell_size", FieldValue::Length(4.0));
    ws.ok();
    accepted(&ws);
    let top = DVec3::new(0.5 * WALL, 0.5 * WIDE, WALL + DEEP);
    // Water stands at its rim up to half of it, and swallows waves.
    assert!(ws.run("ana_free_level"));
    let (body, face) = plane_at(&ws, top, DVec3::Z);
    ws.click_sub(body, SubRef::Face(face), false);
    ws.set_field("f_ana_free_level", FieldValue::Length(2.0 * DEEP));
    ws.ok();
    accepted(&ws);
    // The water stands on the opening from above: all the air below is shut in.
    let v = form(&mut ws);
    assert!(v.numbers["pocket"][0] > 0.0, "{:?}", v.numbers);
    assert!(!v.charts["pockets"].is_empty());
}

/// Water through a plain bore with room to spare over the pressure of its vapour: it does not
/// boil, and no more passes than without any loss.
#[test]
fn water_through_a_bore_does_not_boil_without_need() {
    use crate::flow_tests::{block, put};
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_cavitation"));
    ws.set_field("f_ana_cell_size", FieldValue::Length(2.0));
    ws.set_field("f_ana_cavity_compared", FieldValue::Bool(false));
    ws.set_field("f_ana_cavity_bore", FieldValue::Length(10.0));
    ws.ok();
    accepted(&ws);
    // It waits for openings.
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));
    put(&mut ws, "ana_open_end", 0, &[("f_ana_open_pressure", 2e5)]);
    put(&mut ws, "ana_open_end", 1, &[]);
    let v = form(&mut ws);
    assert!(v.numbers["largest"][0] < 1.0, "{:?}", v.numbers);
    assert!(v.said[0].text.contains("does not boil"), "{:?}", v.said);
    let discharge = v.numbers["discharge"][0];
    assert!((0.6..1.0).contains(&discharge), "{discharge}");
    // The same water leaves as comes.
    let FormCell::Number(leaves) = v.tables["ends"][1][1] else {
        panic!("a number");
    };
    near("what leaves", -leaves, v.numbers["mass"][0], 0.02);
}
