// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small Detail of an analysis: the solids that are computed change, the part
//! does not.

use crate::analysis_state::material;
use crate::bars::{analyse, choose_row, clamp};
use crate::bolted_joint::steel;
use crate::command::FieldValue;
use crate::common::products::{circle, pad, rectangle, top_face};
use crate::naming::SubRef;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::DVec2;
use kangal_kernel::brep::Face;
use kangal_kernel::surface::Surface;
use std::f64::consts::PI;

const BAR: f64 = 120.0 * 20.0 * 10.0;
const DRILLED: f64 = BAR - PI * 10.0;

/// An analysis of a steel bar of 120 by 20 by 10 with a hole of 2 mm through
/// its middle.
fn drilled() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(
        &mut ws,
        false,
        rectangle(DVec2::ZERO, DVec2::new(120.0, 20.0)),
        10.0,
    );
    ws.click_empty();
    assert!(ws.run("sketch"));
    let (body, face) = top_face(&ws);
    ws.click_sub(body, SubRef::Face(face), false);
    circle(DVec2::new(60.0, 10.0), 1.0)(&mut ws);
    assert!(ws.run("exit_sketch"));
    assert!(ws.run("pocket"));
    ws.set_field("f_length", FieldValue::Length(12.0));
    ws.ok();
    accepted(&ws);
    steel(&mut ws);
    analyse(&mut ws);
    ws
}

/// The window brings what an analysis knows of its part up to date with every picture;
/// here it is asked for.
fn near(ws: &mut Workspace, expected: f64) {
    ws.sync_products();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let body = source.solid(None).unwrap().feature;
    let volume = source.volume(body).unwrap();
    assert!((volume - expected).abs() < 1e-6, "{volume} for {expected}");
}

fn density(ws: &Workspace) -> f64 {
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    material(a, &a.studies[0], source).unwrap().density
}

#[test]
fn a_hole_goes_for_the_analysis_alone() {
    let mut ws = drilled();
    near(&mut ws, DRILLED);
    let was = density(&ws);
    assert!(ws.run("ana_small_detail"));
    assert_eq!(ws.list_rows("f_detail_list").len(), 1);
    choose_row(&mut ws, "f_detail_list", 0);
    ws.ok();
    accepted(&ws);
    near(&mut ws, BAR);
    assert_eq!(density(&ws), was);
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let body = source.solid(None).unwrap().feature;
    let notes = source.simpler_notes(&[body], ws.lang);
    assert_eq!(notes.len(), 1, "{notes:?}");
    // The clamp stands where it would without it.
    clamp(&mut ws);

    // Opened again it shows what was chosen; with nothing marked the body is
    // computed as it is drawn.
    assert!(ws.run("ana_small_detail"));
    assert_eq!(ws.list_rows("f_detail_list").len(), 1);
    choose_row(&mut ws, "f_detail_list", 0);
    ws.ok();
    accepted(&ws);
    near(&mut ws, DRILLED);
    assert!(ws.cx.doc.analysis().unwrap().simpler.is_empty());
    assert!(ws.run("undo"));
    near(&mut ws, BAR);
}

#[test]
fn a_plain_box_weighs_what_the_body_does() {
    let mut ws = drilled();
    let was = density(&ws);
    assert!(ws.run("ana_small_detail"));
    let options = &["ana_detail_without", "ana_detail_box", "ana_detail_bar"];
    let selected = 1;
    ws.set_field(
        "f_ana_detail_shape",
        FieldValue::Choice { options, selected },
    );
    ws.ok();
    accepted(&ws);
    near(&mut ws, BAR);
    let mass = density(&ws) * BAR;
    assert!((mass / (was * DRILLED) - 1.0).abs() < 1e-9);
}

#[test]
fn detail_a_clamp_stands_on_stays() {
    let mut ws = drilled();
    assert!(ws.run("ana_clamp"));
    let shape = &ws.cx.build.shapes[0];
    let is_round = |f: &Face| matches!(f.surface, Surface::Cylinder(_));
    let wall = shape.solid.faces.iter().position(is_round).unwrap();
    let body = shape.feature;
    ws.click_sub(body, SubRef::Face(wall), false);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_small_detail"));
    assert_eq!(ws.list_rows("f_detail_list").len(), 1);
    choose_row(&mut ws, "f_detail_list", 0);
    assert!(ws
        .dialog()
        .unwrap()
        .iter()
        .any(|f| f.key == "f_detail_note"));
    ws.ok();
    accepted(&ws);
    near(&mut ws, DRILLED);
}
