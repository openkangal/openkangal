// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sessions with a detail of a bar that a study of the whole bar drives
//! (docs/design/details.md).

use crate::analysis::Shared;
use crate::analysis_state::Status;
use crate::bars::{analysis_of, choose_row, clamp, press, Made};
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::{pad, rectangle};
use crate::common::studies::begin_study;
use crate::static_case_tests::{accepted, solve};
use crate::study_map::MapEdit;
use crate::workspace::{DocumentKind, Workspace};
use glam::{DVec2, DVec3};

/// The bar under 1000 N along it, then a second body in its part: the piece
/// from 40 to 80 mm.
fn bar_with_a_piece() -> Workspace {
    let mut ws = analysis_of(Made::OneBody);
    clamp(&mut ws);
    press(&mut ws, 1000.0);
    solve(&mut ws);
    let of = |ws: &Workspace, kind: DocumentKind| {
        let mut all = ws.documents().into_iter();
        all.find(|d| d.kind == kind).unwrap().id
    };
    let (part, ana) = (of(&ws, DocumentKind::Part), of(&ws, DocumentKind::Analysis));
    ws.activate_document(part);
    ws.click_empty();
    assert!(ws.run("insert_body"));
    let corners = [DVec2::new(40.0, 0.0), DVec2::new(80.0, 20.0)];
    pad(&mut ws, false, rectangle(corners[0], corners[1]), 10.0);
    steel(&mut ws);
    ws.activate_document(ana);
    ws.sync_products();
    solve(&mut ws);
    ws
}

/// A second static study with a mesh of its own on the piece.
fn study_of_the_piece(ws: &mut Workspace, from: Option<usize>) {
    assert!(begin_study(ws, "ana_case_static"));
    choose_row(ws, "f_ana_base", 1);
    if let Some(row) = from {
        choose_row(ws, "f_ana_feed_cut", row);
    }
    ws.ok();
    accepted(ws);
    // Its mesh is not that of the whole.
    let id = ws.current_study().unwrap();
    let mesh = MapEdit::Disconnect(vec![(Shared::Mesh, id)]);
    ws.map_edit(&mesh).unwrap();
    let source = ws.cx.analysis.source.as_ref().unwrap();
    let piece = source.solids().nth(1).expect("the piece").feature;
    assert!(ws.run("ana_mesh"));
    ws.click(piece, false);
    ws.set_field("f_ana_size", FieldValue::Length(4.0));
    ws.ok();
    accepted(ws);
}

fn hold_the_cut(ws: &mut Workspace) {
    assert!(ws.run("ana_cut_held"));
    click_at(ws, DVec3::new(40.0, 10.0, 5.0), -DVec3::X);
    click_at(ws, DVec3::new(80.0, 10.0, 5.0), DVec3::X);
    ws.ok();
    accepted(ws);
}

fn status_after_compute(ws: &mut Workspace) -> Option<Status> {
    assert!(ws.run("ana_compute"));
    ws.ok();
    ws.cancel();
    ws.analysis_status()
}

/// 1000 N on 200 mm²: the piece in the middle of the bar has its 5 MPa, and
/// the solution says how well the cut agrees.
#[test]
fn a_piece_of_a_bar_moves_with_the_bar() {
    let mut ws = bar_with_a_piece();
    study_of_the_piece(&mut ws, Some(1));
    hold_the_cut(&mut ws);
    let v = solve(&mut ws);
    assert!((v.max_von_mises - 5.0).abs() < 0.1, "{v:?}");
    let a = ws.cx.doc.analysis().unwrap();
    let notes = &a.studies[1].solution.as_ref().unwrap().notes;
    assert!(
        notes.iter().any(|n| n.starts_with("On the cut")),
        "{notes:?}"
    );
    assert!(
        !notes.iter().any(|n| n.contains("not in the body")),
        "{notes:?}"
    );
}

#[test]
fn a_cut_without_the_study_of_the_whole_is_refused() {
    let mut ws = bar_with_a_piece();
    study_of_the_piece(&mut ws, None);
    hold_the_cut(&mut ws);
    let status = status_after_compute(&mut ws);
    assert!(matches!(status, Some(Status::Failed(_))), "{status:?}");
}
