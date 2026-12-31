// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bends of sheet metal in a Thin Part study as they were made
//! (docs/design/thin-part-case.md, "Bends as they were made").

use crate::analysis::Values;
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::studies::begin_study;
use crate::parts;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};

/// 100 x 60, 2 thick, a wall 20 high bent up with 3 at x = 100, held at x = 0
/// and pushed at the wall, computed.
fn computed(as_made: bool) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    assert!(ws.run("sm_parameters"));
    ws.set_field("f_sm_thickness", FieldValue::Length(2.0));
    ws.set_field("f_sm_bend_radius", FieldValue::Length(3.0));
    ws.ok();
    parts::sketch_on(&mut ws, "xy plane");
    parts::rectangle(&mut ws, DVec2::ZERO, DVec2::new(100.0, 60.0));
    let base = parts::exit(&mut ws);
    ws.click_empty();
    assert!(ws.run("sm_wall"));
    ws.click(base, false);
    parts::ok(&mut ws, "wall");
    ws.click_empty();
    assert!(ws.run("sm_wall_on_edge"));
    parts::click_edge(&mut ws, DVec3::new(100.0, 30.0, 2.0), false);
    ws.set_field("f_sm_wall_on_edge_height", FieldValue::Length(20.0));
    parts::ok(&mut ws, "wall on edge");
    ws.click_empty();
    steel(&mut ws);
    analyse(&mut ws);
    assert!(ws.run("ana_mesh"));
    ws.set_field("f_ana_size", FieldValue::Length(4.0));
    ws.ok();
    accepted(&ws);
    assert!(begin_study(&mut ws, "ana_case_thin_part"));
    ws.set_field("f_ana_thin_bends", FieldValue::Bool(as_made));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_clamp"));
    click_at(&mut ws, DVec3::new(0.0, 30.0, 1.0), -DVec3::X);
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_force"));
    click_at(&mut ws, DVec3::new(100.0, 30.0, 12.0), DVec3::X);
    ws.set_field("f_ana_force_x", FieldValue::Number(20.0));
    ws.ok();
    accepted(&ws);
    let id = ws.current_study().unwrap();
    assert!(ws.compute_studies(Some(id)));
    ws.ok();
    assert_eq!(ws.error, None);
    ws
}

/// The largest displacement and the notes.
fn pushed(as_made: bool) -> (f64, String) {
    let ws = computed(as_made);
    let id = ws.current_study().unwrap();
    let a = ws.cx.doc.analysis().unwrap();
    let solved = a.study(id).unwrap().solution.as_ref().unwrap();
    let Values::Form(v) = &solved.values else {
        panic!("{:?}", solved.values);
    };
    (v.numbers["max_displacement"][0], solved.notes.join("\n"))
}

#[test]
fn a_bend_counts_with_the_wall_that_is_left() {
    let (drawn, said) = pushed(false);
    assert!(!said.contains("as they were made"), "{said}");
    let (made, said) = pushed(true);
    assert!(said.contains("1 bends count as they were made"), "{said}");
    // The bend is a short piece of the way, and a little softer.
    assert!(made > drawn && made < 1.1 * drawn, "{made} for {drawn}");
}

/// The sheet shown flat is another shape than the one that was computed.
#[test]
fn a_result_does_not_hold_for_the_sheet_shown_flat() {
    let mut ws = computed(false);
    let ana = ws.active_document().unwrap();
    let mut all = ws.documents().into_iter().map(|d| d.id);
    let part = all.find(|d| *d != ana).unwrap();
    for is_flat in [true, false] {
        ws.activate_document(part);
        ws.click_empty();
        assert!(ws.run("sm_fold_unfold"));
        ws.activate_document(ana);
        ws.sync_products();
        let holds = ws.analysis_status() == Some(Status::UpToDate);
        assert_eq!(holds, !is_flat, "{:?}", ws.analysis_status());
    }
}
