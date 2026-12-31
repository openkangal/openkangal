// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sessions with a closed room (docs/design/closed-rooms.md): which studies
//! take it, what its window asks, and what is said when nothing closes it.

use crate::analysis::Values;
use crate::analysis_state::Status;
use crate::bars::{analyse, analysis_of, clamp, Made, LENGTH};
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// Why the current study did not come to an end.
fn refused(ws: &mut Workspace) -> String {
    let id = ws.current_study().unwrap();
    ws.compute_studies(Some(id));
    ws.ok();
    match ws.analysis_status() {
        Some(Status::Failed(why)) => why.to_string(),
        other => panic!("{other:?}"),
    }
}

/// A held bar with a Nonlinear Static study and a room on its free end.
fn on_the_end(large: bool) -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    // A static case does not know it.
    assert!(ws.disabled_reason("ana_closed_room").is_some());
    assert!(begin_study(&mut ws, "ana_case_nonlinear"));
    // Held as the static case is.
    choose(&mut ws, "f_ana_copy", "Static.1");
    ws.set_field("f_ana_large", FieldValue::Bool(large));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_closed_room"));
    click_at(&mut ws, DVec3::new(LENGTH, 10.0, 5.0), DVec3::X);
    ws.set_field("f_ana_closed_pressure", FieldValue::Number(0.5));
    ws.ok();
    accepted(&ws);
    ws
}

#[test]
fn a_room_is_typed_and_kept() {
    let ws = on_the_end(true);
    let id = ws.current_study().unwrap();
    let study = ws.cx.doc.analysis().unwrap().study(id).unwrap();
    let last = study.loads.last().unwrap();
    assert_eq!(last.name, "Closed Room.1");
    let crate::analysis::Load::Form(f) = last.what else {
        panic!("{:?}", last.what);
    };
    assert_eq!(f.settings.get("pressure"), 0.5);
    assert_eq!(f.settings.chosen("fill"), "gas");
}

#[test]
fn one_face_closes_no_room() {
    let why = refused(&mut on_the_end(true));
    assert!(why.contains("open edge"), "{why}");
}

#[test]
fn a_room_needs_faces_that_move() {
    let why = refused(&mut on_the_end(false));
    assert!(why.contains("large displacements"), "{why}");
}

/// Inside of the hollow cube, mm, whose walls are [`WALL`] thick.
const INSIDE: f64 = 20.0;
const WALL: f64 = 10.0;

fn number(ws: &mut Workspace, key: &'static str, value: f64) {
    ws.set_field(key, FieldValue::Number(value));
}

fn choice(ws: &mut Workspace, key: &'static str, selected: usize) {
    let options = &[];
    ws.set_field(key, FieldValue::Choice { options, selected });
}

/// A steel cube hollowed without an opening, free to grow away from three of
/// its faces, under study `command`; its hollow is full of air at 0.5 MPa, at the
/// volume as drawn.
fn hollow_cube(command: &str, large: &'static str, yields: &'static str) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let side = INSIDE + 2.0 * WALL;
    pad(
        &mut ws,
        false,
        rectangle(DVec2::ZERO, DVec2::splat(side)),
        side,
    );
    assert!(ws.run("shell"));
    ws.set_field("f_shell_inside", FieldValue::Length(WALL));
    ws.ok();
    assert_eq!(ws.error, None);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(begin_study(&mut ws, command));
    ws.set_field(large, FieldValue::Bool(true));
    ws.set_field(yields, FieldValue::Bool(false));
    ws.ok();
    accepted(&ws);
    let middle = DVec3::splat(0.5 * side);
    let axes = [DVec3::X, DVec3::Y, DVec3::Z];
    assert!(ws.run("ana_slider"));
    for axis in axes {
        click_at(&mut ws, middle - 0.5 * side * axis, -axis);
    }
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_closed_room"));
    for axis in axes {
        // The steel looks into the hollow.
        click_at(&mut ws, middle - 0.5 * INSIDE * axis, axis);
        click_at(&mut ws, middle + 0.5 * INSIDE * axis, -axis);
    }
    number(&mut ws, "f_ana_closed_pressure", 0.5);
    choice(&mut ws, "f_ana_closed_full", 1);
    ws.ok();
    accepted(&ws);
    ws
}

fn solved(ws: &mut Workspace) -> Values {
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let a = ws.cx.doc.analysis().unwrap();
    let solution = a.study(id).unwrap().solution.as_ref().unwrap();
    solution.values.clone()
}

/// Warmed by 300 degrees the cube grows by `s = alpha dT` along every axis, and
/// the air in it falls to `P0 (1 + s)^(-3 * 1.4)`, whatever the mesh. The walls
/// give way to the air by some 1e-5, next to nothing beside `s`.
#[test]
fn a_hollow_that_grows_lets_its_air_down() {
    let mut ws = hollow_cube("ana_case_nonlinear", "f_ana_large", "f_ana_yields");
    assert!(ws.run("ana_temperature"));
    number(&mut ws, "f_ana_warmer", 300.0);
    ws.ok();
    accepted(&ws);
    let grows = {
        let a = ws.cx.doc.analysis().unwrap();
        let source = ws.cx.analysis.source.as_ref().unwrap();
        let steel = crate::analysis_state::material(a, &a.studies[0], source).unwrap();
        300.0 * steel.thermal_expansion
    };
    let Values::Nonlinear(v) = solved(&mut ws) else {
        panic!("another kind of values");
    };
    let room = &v.rooms[0];
    assert_eq!((v.rooms.len(), &*room.name), (1, "Closed Room.1"));
    let full = 0.5 + 0.101325;
    let falls = full * (1.0 - (1.0 + grows).powf(-4.2));
    let [at, over] = room.points[room.points.len() - 1];
    assert!((at - 1.0).abs() < 1e-9, "{at}");
    assert!(((0.5 - over) / falls - 1.0).abs() < 0.02, "{over}, {falls}");
    // Results draws it.
    assert!(ws.run("ana_results"));
    assert_eq!(ws.chart("f_ana_room_over_load").series.len(), 1);
    ws.cancel();
}

/// Let in at once the air shakes the thick walls next to nothing, so it stays as
/// it is.
#[test]
fn a_motion_keeps_its_room() {
    let command = "ana_case_nonlinear_motion";
    let mut ws = hollow_cube(command, "f_ana_motion_large", "f_ana_motion_yields");
    // Some swings of the walls, which take about 1e-5 s each: the usual length
    // would be a thousand of them.
    let study = ws.current_study().unwrap();
    assert!(ws.edit_study(study));
    number(&mut ws, "f_ana_motion_length", 1e-4);
    ws.ok();
    accepted(&ws);
    let Values::Form(v) = solved(&mut ws) else {
        panic!("another kind of values");
    };
    let (name, points) = &v.charts["rooms"][0];
    assert_eq!(name, "Closed Room.1");
    assert!(points.len() > 5);
    let last = points[points.len() - 1];
    assert!((last[1] - 0.5).abs() < 1e-3, "{last:?}");
}
