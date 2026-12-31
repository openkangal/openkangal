// SPDX-License-Identifier: AGPL-3.0-or-later
//! Floating study in the window (docs/design/floating.md): a block of 100 by 20 by 10 that is
//! half as heavy as water.

use crate::analysis::{FormCell, FormValues, Values};
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::naming::SubRef;
use crate::static_case_tests::{accepted, plane_at};
use crate::studies_tests::choose;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

const LONG: f64 = 100.0;
const WIDE: f64 = 20.0;
const HIGH: f64 = 10.0;

fn block() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(
        &mut ws,
        false,
        rectangle(DVec2::ZERO, DVec2::new(LONG, WIDE)),
        HIGH,
    );
    analyse(&mut ws);
    ws
}

fn number(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Number(v));
}

fn length(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Length(v));
}

/// With a typed mass that makes it 4 mm deep, its middle 6 mm over the bottom.
fn typed(ws: &mut Workspace) {
    assert!(begin_study(ws, "ana_case_floating"));
    number(ws, "f_ana_float_water", 1000.0);
    choose(ws, "f_ana_float_weighs", "Typed, with its middle");
    number(ws, "f_ana_float_own_mass", LONG * WIDE * 4.0 * 1e-6);
    length(ws, "f_ana_float_own_x", 0.5 * LONG);
    length(ws, "f_ana_float_own_y", 0.5 * WIDE);
    length(ws, "f_ana_float_own_z", 6.0);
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

#[track_caller]
fn near(got: f64, want: f64, off: f64) {
    assert!((got - want).abs() < off, "{got} for {want}");
}

#[test]
fn a_block_floats_as_the_book_says() {
    let mut ws = block();
    assert!(ws.disabled_reason("ana_float_opening").is_some());
    typed(&mut ws);
    // Its deck is to stay dry.
    assert!(ws.run("ana_float_opening"));
    let (body, face) = plane_at(&ws, DVec3::new(50.0, 10.0, HIGH), DVec3::Z);
    ws.click_sub(body, SubRef::Face(face), false);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    near(v.numbers["draught"][0], 4.0, 1e-6);
    near(v.numbers["heel"][0], 0.0, 1e-9);
    near(v.numbers["holds"][0], 13.0 / 3.0, 1e-6);
    near(v.numbers["gone"][0].to_degrees(), 78.5495, 1e-3);
    // By then the other side of the bottom is out of the water: under it lies a triangle of 80 mm²
    // as high as the block, so the tangent is 10² / 160.
    near(v.numbers["wet_at"][0].to_degrees(), 32.00538, 1e-3);
    near(v.numbers["area"][0], 1.0981e-3, 1e-6);
    // Alike to both sides: from upright on.
    assert_eq!(v.tables["arms"][0][0], FormCell::Number(0.0));
    let FormCell::Number(over) = v.tables["dry"][0][1] else {
        panic!("a number");
    };
    near(over, 6.0, 1e-6);
    // Nobody knows where a typed mass lies along it.
    assert!(!v.charts.contains_key("moment"));
}

#[test]
fn a_weight_beside_the_middle_makes_it_lean() {
    let mut ws = block();
    typed(&mut ws);
    assert!(ws.run("ana_float_weight"));
    number(&mut ws, "f_ana_float_mass", 500e-6);
    length(&mut ws, "f_ana_float_x", 70.0);
    length(&mut ws, "f_ana_float_y", 13.0);
    length(&mut ws, "f_ana_float_z", 10.0);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    near(v.numbers["heel"][0].to_degrees().abs(), 2.69771, 1e-3);
    near(v.numbers["mass"][0], 8500e-6, 1e-12);
    // The two sides differ now.
    let FormCell::Number(first) = v.tables["arms"][0][0] else {
        panic!("a number");
    };
    assert!(first < 0.0);
}

#[test]
fn a_block_too_heavy_is_told_to_sink() {
    let mut ws = block();
    assert!(begin_study(&mut ws, "ana_case_floating"));
    choose(&mut ws, "f_ana_float_weighs", "Typed, with its middle");
    number(&mut ws, "f_ana_float_own_mass", 1.0);
    ws.ok();
    accepted(&ws);
    let id = ws.current_study().unwrap();
    ws.compute_studies(Some(id));
    ws.ok();
    let Some(Status::Failed(why)) = ws.analysis_status() else {
        panic!("{:?}", ws.analysis_status());
    };
    assert!(why.contains("sinks"), "{why}");
}
