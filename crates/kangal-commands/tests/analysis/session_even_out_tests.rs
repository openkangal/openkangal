// SPDX-License-Identifier: AGPL-3.0-or-later
//! Even Out Stress in the window (docs/design/even-out-stress.md): the
//! corner of a stepped bar that is pulled.

use crate::analysis::{item, FormValues, Values};
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::pad;
use crate::common::studies::begin_study;
use crate::doc::FeatureKind;
use crate::implicit::GridKind;
use crate::session::Session;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

const LONG: f64 = 60.0;
const STEP: f64 = 30.0;
const HIGH: f64 = 20.0;
const LOW: f64 = 10.0;
const THICK: f64 = 6.0;

fn side(s: &mut Session) {
    assert!(s.run("profile"));
    let corners = [
        (0.0, 0.0),
        (LONG, 0.0),
        (LONG, LOW),
        (STEP, LOW),
        (STEP, HIGH),
        (0.0, HIGH),
    ];
    for (x, y) in corners.into_iter().chain([corners[0]]) {
        s.point(DVec2::new(x, y), 0.01);
    }
}

fn length(ws: &mut Workspace, key: &'static str, v: f64) {
    ws.set_field(key, FieldValue::Length(v));
}

/// The bar, clamped at its high end and pulled at its low one, with a case
/// that may only add material.
fn bar() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(&mut ws, false, side, THICK);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_even"));
    length(&mut ws, "f_ana_even_outwards", 5.0);
    length(&mut ws, "f_ana_even_inwards", 0.0);
    length(&mut ws, "f_ana_even_voxel", 1.0);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(0.0, 0.5 * HIGH, 0.5 * THICK), -DVec3::X);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_pressure"));
    click_at(&mut ws, DVec3::new(LONG, 0.5 * LOW, 0.5 * THICK), DVec3::X);
    ws.set_field("f_ana_pressure", FieldValue::Number(-20.0));
    ws.ok();
    accepted(&ws);
    ws
}

/// The two faces of the corner may move.
fn corner(ws: &mut Workspace) {
    let id = ws.current_study().unwrap();
    ws.click_empty();
    ws.click(item(id), false);
    assert!(ws.run("ana_moving_faces"));
    click_at(
        ws,
        DVec3::new(STEP, 0.5 * (LOW + HIGH), 0.5 * THICK),
        DVec3::X,
    );
    click_at(
        ws,
        DVec3::new(0.5 * (STEP + LONG), LOW, 0.5 * THICK),
        DVec3::Y,
    );
    ws.ok();
    accepted(ws);
}

fn solved(ws: &Workspace) -> FormValues {
    let a = ws.cx.doc.analysis().unwrap();
    let study = a.study(ws.current_study().unwrap()).unwrap();
    match &study.solution.as_ref().unwrap().values {
        Values::Form(v) => v.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_corner_grows_a_fillet_and_goes_into_the_part() {
    let mut ws = bar();
    // Nothing says yet what may move.
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_ne!(ws.analysis_status(), Some(Status::UpToDate));
    if ws.active_id().is_some() {
        ws.cancel();
    }
    corner(&mut ws);
    assert!(ws.run("ana_compute"));
    ws.ok();
    assert_eq!(ws.error, None);
    if ws.active_id().is_some() {
        ws.cancel();
    }
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let v = solved(&ws);
    let of = |id: &str| v.numbers[id][0];
    // The thin end carries 20 MPa; the corner had a peak above that.
    assert!(of("before") > 25.0, "{}", of("before"));
    assert!(of("after") < 0.95 * of("before"), "{}", of("after"));
    assert!((0.5..6.0).contains(&of("moved")), "{}", of("moved"));
    assert!((0.0..10.0).contains(&of("added")), "{}", of("added"));
    assert_eq!(v.body.as_ref().unwrap().kind, GridKind::Field);

    let part = ws.cx.analysis.source.as_ref().unwrap().link.id.clone();
    let shapes = |ws: &Workspace| -> usize {
        let given = |f: &&crate::doc::Feature| matches!(&f.kind, FeatureKind::Implicit(b) if b.origin.is_some());
        let all = ws.documents().into_iter();
        let mut docs = all.filter_map(|d| ws.document(d.id)).map(|s| &s.cx.doc);
        let own = docs.find(|d| d.meta.id == part).unwrap();
        own.state.features.iter().filter(given).count()
    };
    assert!(ws.run("ana_shape_to_part"));
    ws.ok();
    ws.take_file_request();
    assert_eq!(ws.error, None);
    assert_eq!(shapes(&ws), 1);
    assert!(ws.run("undo"));
    assert_eq!(shapes(&ws), 0);
}
