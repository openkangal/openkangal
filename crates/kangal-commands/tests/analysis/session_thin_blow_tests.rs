// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin Part Blow study in the window (docs/design/walls-in-a-blow.md): a steel
//! strip of 100 by 20 by 2 that flies, and one that is struck.

use crate::analysis::{FormCell, FormValues, Values, Weight};
use crate::analysis_state::Status;
use crate::bars::{analyse, choose_row};
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

const LONG: f64 = 100.0;
const WIDE: f64 = 20.0;
const THICK: f64 = 2.0;

/// The strip with elements of 10 mm.
fn strip() -> Workspace {
    strip_with(THICK, false)
}

/// `foot`: a block of 20 by 20 by 10 at its far end, as a second body.
fn strip_with(thick: f64, foot: bool) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    let corners = [DVec2::ZERO, DVec2::new(LONG, WIDE)];
    pad(&mut ws, false, rectangle(corners[0], corners[1]), thick);
    if foot {
        ws.click_empty();
        assert!(ws.run("insert_body"));
        let corners = [DVec2::new(LONG, 0.0), DVec2::new(LONG + 20.0, WIDE)];
        pad(&mut ws, false, rectangle(corners[0], corners[1]), 10.0);
    }
    steel(&mut ws);
    analyse(&mut ws);
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(10.0));
    ws.ok();
    accepted(&ws);
    ws
}

fn has(ws: &Workspace, key: &str) -> bool {
    ws.dialog().unwrap().iter().any(|f| f.key == key)
}

fn number(ws: &mut Workspace, key: &'static str, value: f64) {
    ws.set_field(key, FieldValue::Number(value));
}

fn compute(ws: &mut Workspace) {
    let id = ws.current_study().unwrap();
    ws.compute_studies(Some(id));
    ws.ok();
}

fn solved(ws: &mut Workspace) -> FormValues {
    compute(ws);
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    match &a.study(id).unwrap().solution.as_ref().unwrap().values {
        Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

fn clamp(ws: &mut Workspace) {
    assert!(ws.run("ana_clamp"));
    click_at(ws, DVec3::new(0.0, 0.5 * WIDE, 0.5 * THICK), -DVec3::X);
    ws.ok();
    accepted(ws);
}

#[test]
fn a_strip_flies_flat_against_a_wall() {
    let mut ws = strip();
    assert!(begin_study(&mut ws, "ana_case_thin_blow"));
    // Nothing is asked for that does nothing.
    assert!(!has(&ws, "f_ana_tblow_mass") && has(&ws, "f_ana_far_points"));
    ws.set_field("f_ana_far_yields", FieldValue::Bool(false));
    assert!(!has(&ws, "f_ana_far_points"));
    number(&mut ws, "f_ana_tblow_speed", 1000.0);
    number(&mut ws, "f_ana_tblow_time", 1e-4);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    assert!(v.numbers["largest_force"][0] > 0.0);
    assert!(v.numbers["energy_off"][0] < 5.0, "{:?}", v.numbers);
    assert!(!v.numbers.contains_key("way"));
    assert!(v.said.iter().all(|s| s.weight != Weight::Critical));
    assert_eq!(v.tables["walls"].len(), 1);
    assert!(v.tables["moments"].len() >= 2);
    assert!(ws.run("ana_results"));
    assert!(ws.preview.is_some());
    ws.cancel();
    // What each kind asks for is kept with the study.
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert_eq!(back.analysis(), ws.cx.doc.analysis());

    // Held it does not fly, and that is said.
    clamp(&mut ws);
    compute(&mut ws);
    let status = ws.analysis_status().map(|s| s.text(ws.lang)).unwrap();
    assert!(status.contains("cannot be held"), "{status}");
}

/// A block of 1 kg with 1 m/s against the free end of a held strip.
#[test]
fn a_block_strikes_the_end_of_a_strip() {
    let mut ws = strip();
    assert!(begin_study(&mut ws, "ana_case_thin_blow"));
    let options = &["ana_tblow_wall", "ana_tblow_block"];
    let selected = 1;
    ws.set_field("f_ana_tblow_hits", FieldValue::Choice { options, selected });
    number(&mut ws, "f_ana_tblow_mass", 1.0);
    number(&mut ws, "f_ana_tblow_speed", 1000.0);
    number(&mut ws, "f_ana_tblow_x", -1.0);
    number(&mut ws, "f_ana_tblow_z", 0.0);
    number(&mut ws, "f_ana_tblow_time", 3e-5);
    ws.ok();
    accepted(&ws);
    clamp(&mut ws);
    let v = solved(&mut ws);
    // As far as it flew; the strip slows it by a few percent.
    let way = v.numbers["way"][0];
    assert!((0.026..0.0301).contains(&way), "{way}");
    assert!(v.numbers["mean_force"][0] > 0.0);
    assert!(v.numbers["largest_force"][0] >= v.numbers["mean_force"][0]);
}

fn taken_as(ws: &mut Workspace, selected: usize) {
    let options = &[
        "ana_thin_as_wall",
        "ana_thin_as_bar",
        "ana_frame_as_rope",
        "ana_thin_as_solid",
    ];
    ws.set_field("f_ana_thin_taken", FieldValue::Choice { options, selected });
}

/// The strip as a bar, and as a rope: both fly against the wall.
#[test]
fn a_bar_and_a_rope_fly() {
    for (kind, word) in [(1, "bar"), (2, "rope")] {
        let mut ws = strip();
        assert!(begin_study(&mut ws, "ana_case_thin_blow"));
        choose_row(&mut ws, "f_ana_tblow_bodies", 0);
        taken_as(&mut ws, kind);
        number(&mut ws, "f_ana_tblow_speed", 1000.0);
        number(&mut ws, "f_ana_tblow_time", 2e-5);
        ws.ok();
        accepted(&ws);
        let v = solved(&mut ws);
        assert!(v.numbers["largest_force"][0] > 0.0);
        assert_eq!(v.tables["taken"][0][1], FormCell::Text(word.into()));
    }
}

/// The foot is no wall: taken as a solid it flies along, bonded to the strip.
#[test]
fn a_thick_body_goes_along_as_a_solid() {
    let mut ws = strip_with(THICK, true);
    assert!(begin_study(&mut ws, "ana_case_thin_blow"));
    choose_row(&mut ws, "f_ana_tblow_bodies", 1);
    taken_as(&mut ws, 3);
    number(&mut ws, "f_ana_tblow_speed", 1000.0);
    number(&mut ws, "f_ana_tblow_time", 2e-5);
    ws.ok();
    accepted(&ws);
    let v = solved(&mut ws);
    assert!(v.numbers["largest_force"][0] > 0.0);
    let taken = &v.tables["taken"];
    assert_eq!(taken[0][1], FormCell::Text("walls".into()));
    assert_eq!(taken[1][1], FormCell::Text("solid".into()));
    assert_eq!(v.tables["walls"].len(), 1);
}

/// Compute names the strip before an impact on it is computed, and makes the study
/// that fits, with its speed and its way.
#[test]
fn an_impact_of_a_strip_is_led_here() {
    // Of 2 mm it is as much a bar as a sheet.
    let mut ws = strip_with(1.0, false);
    assert!(begin_study(&mut ws, "ana_case_impact"));
    number(&mut ws, "f_ana_hit_speed", 3.0);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_compute"));
    let rows = ws.list_rows("f_ana_notes").into_iter();
    let said: Vec<String> = rows.filter_map(|r| r.text).collect();
    let said = said.join("\n");
    assert!(said.contains("Thin Part Blow"), "{said}");
    assert!(!has(&ws, "f_ana_as_thin"));
    ws.press("f_ana_as_thin_blow");
    assert_eq!(ws.error, None);
    ws.cancel();
    let a = ws.cx.doc.analysis().unwrap();
    let made = a.studies.last().unwrap();
    assert_eq!(made.kind.command(), "ana_case_thin_blow");
    let own = made.kind.form().unwrap().settings;
    assert_eq!([own.get("speed"), own.get("way_z")], [3000.0, -1.0]);
}
