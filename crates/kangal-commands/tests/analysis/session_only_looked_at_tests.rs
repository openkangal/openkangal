// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a study does not read leaves its result as it is: a body of the part
//! is painted, hidden or renamed (docs/design/analysis-document.md, "States").

use crate::analysis_state::Status;
use crate::bars::{analysis_of, clamp, press, Made};
use crate::command::FieldValue;
use crate::doc::FeatureKind;
use crate::plies_in_study_tests::{pulled, strip};
use crate::static_case_tests::{accepted, bracket_and_analysis, set_up, solve};
use crate::workspace::{DocumentId, Workspace};
use std::sync::Arc;

/// The part and the analysis that is in front.
fn both(ws: &Workspace) -> (DocumentId, DocumentId) {
    let ana = ws.active_document().unwrap();
    let mut all = ws.documents().into_iter().map(|d| d.id);
    (all.find(|d| *d != ana).unwrap(), ana)
}

/// The analysis in front, after its part as the window has it in every frame.
fn look_at(ws: &mut Workspace, ana: DocumentId) {
    ws.activate_document(ana);
    ws.sync_products();
}

fn hide(ws: &mut Workspace, body: crate::doc::FeatureId) {
    ws.click_empty();
    ws.click(body, false);
    assert!(ws.run("hide_show"));
    ws.click_empty();
}

#[test]
fn hidden_and_renamed_bodies_keep_the_result() {
    let mut ws = analysis_of(Made::TwoBodies);
    clamp(&mut ws);
    press(&mut ws, 1000.0);
    assert!(ws.compute_studies(None));
    ws.ok();
    assert_eq!(ws.error, None);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    let (part, ana) = both(&ws);
    ws.activate_document(part);
    let body = ws.cx.doc.state.features.iter();
    let body = body.rev().find(|f| matches!(f.kind, FeatureKind::Body));
    let body = body.unwrap().id;
    hide(&mut ws, body);
    look_at(&mut ws, ana);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    ws.activate_document(part);
    ws.cx.doc.checkpoint();
    ws.cx.doc.feature_mut(body).unwrap().name = "Tip".into();
    ws.rebuild();
    look_at(&mut ws, ana);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
}

/// The plies are not laid again for a hidden body, which takes seconds each; for
/// another angle they are, and the result is old.
#[test]
fn plies_are_read_again_only_when_they_changed() {
    let (mut ws, middle) = strip(&[]);
    pulled(&mut ws, middle, false);
    let (part, ana) = both(&ws);
    let laid = |ws: &Workspace| {
        let source = ws.cx.analysis.source.as_ref().unwrap();
        let body = source.solids().find_map(|s| source.layup(s.feature));
        body.unwrap().laid.clone().unwrap()
    };
    let before = laid(&ws);
    ws.activate_document(part);
    let layup = ws.cx.doc.state.features.iter();
    let mut layup = layup.filter(|f| matches!(f.kind, FeatureKind::Layup(_)));
    let layup = layup.next().unwrap().id;
    hide(&mut ws, layup);
    look_at(&mut ws, ana);
    assert_eq!(ws.analysis_status(), Some(Status::UpToDate));
    assert!(Arc::ptr_eq(&before, &laid(&ws)), "laid again for nothing");

    ws.activate_document(part);
    hide(&mut ws, layup);
    ws.activate(layup);
    ws.set_field(
        "f_layup_plies",
        FieldValue::List {
            rows: 16,
            selected: Some(1),
        },
    );
    ws.set_field_text("f_layup_plies[Ply.1, #2]", "30");
    ws.ok();
    assert_eq!(ws.error, None);
    look_at(&mut ws, ana);
    assert_eq!(
        ws.analysis_status(),
        Some(Status::OutOfDate { computed: true })
    );
    assert!(!Arc::ptr_eq(&before, &laid(&ws)));
}

/// The play all holes are cut with stands in no feature.
#[test]
fn another_play_of_the_holes_puts_the_result_out_of_date() {
    let (mut ws, part, ana) = bracket_and_analysis(true);
    set_up(&mut ws, 0.5);
    solve(&mut ws);
    for (play, status) in [
        (0.3, Status::OutOfDate { computed: true }),
        (0.0, Status::UpToDate),
    ] {
        ws.activate_document(part);
        ws.click_empty();
        assert!(ws.run("hole_list"));
        ws.set_field("f_hole_play", FieldValue::Length(play));
        ws.ok();
        accepted(&ws);
        look_at(&mut ws, ana);
        assert_eq!(ws.analysis_status(), Some(status), "{play}");
    }
}
