// SPDX-License-Identifier: AGPL-3.0-or-later
//! Programs over free forms, driven through the session like a user
//! (docs/design/tool-paths-forms.md): what is written is read back and held
//! against the part by hand.

use crate::command::{FieldValue, FileRequest};
use crate::parts::{self, click_face};
use crate::session::Session;
use crate::steps::*;
use glam::DVec3;
use kangal_paths::moves::Move;
use kangal_paths::reader::read;

/// 60 x 40 x 20 with an edge cut off by 12 at 45 degrees at x 60, z 20.
fn slanted() -> Session {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (60.0, 40.0)], "pad", 20.0, false);
    parts::chamfer(&mut s, &[DVec3::new(60.0, 20.0, 20.0)], 12.0).expect("chamfer");
    s.click_empty();
    let whole = 60.0 * 40.0 * 20.0;
    assert!((whole - volume(&s) - 0.5 * 144.0 * 40.0).abs() < 1e-3);
    s
}

fn choice(selected: usize) -> FieldValue {
    FieldValue::Choice {
        options: &[],
        selected,
    }
}

fn written(s: &mut Session) -> Vec<Move> {
    s.press("f_frm_compute");
    let said = s.field_text("f_tpa_said");
    s.press("f_tpa_write");
    assert_eq!(s.error, None, "{said}");
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no file: {said}");
    };
    read(&String::from_utf8(bytes).unwrap()).expect("it reads back")
}

/// The height of the part under a place, from its top; `None` beside it.
fn part(p: DVec3) -> f64 {
    match p.x <= 60.0 && p.x >= 0.0 && p.y >= 0.0 && p.y <= 40.0 {
        true => (48.0 - p.x).min(0.0),
        false => -20.0,
    }
}

#[test]
fn a_slanted_part_is_roughed_and_finished() {
    let mut s = slanted();
    assert!(s.run("make_form_program"));
    click_face(&mut s, DVec3::new(20.0, 20.0, 0.0), false);
    assert_eq!(s.error, None);
    s.set_field("f_tpa_zero", choice(0));
    s.set_field("f_mil_cutter", FieldValue::Length(8.0));
    s.set_field("f_mil_deep", FieldValue::Length(3.0));
    let moves = written(&mut s);
    let mut at = DVec3::ZERO;
    let mut ends = Vec::new();
    for m in &moves {
        at = m.end(at);
        ends.push(at);
    }
    // The part lies on the face: seen from above X may run either way, so the
    // slope is looked for on both sides.
    let low = |x: f64, p: &DVec3| part(DVec3::new(x, p.y, p.z));
    let good = |turn: bool| {
        ends.iter().all(|p| {
            let x = if turn { 60.0 - p.x } else { p.x };
            p.z > low(x, p) - 0.05
        })
    };
    assert!(good(false) || good(true), "the middle is in the part");
    assert!(ends.iter().any(|p| (p.z + 20.0).abs() < 1e-3));

    // A ball by lines, by the ridge: on the slope no farther apart than asked.
    assert!(s.run("make_form_program"));
    click_face(&mut s, DVec3::new(20.0, 20.0, 0.0), false);
    s.set_field("f_frm_kind", choice(1));
    s.set_field("f_mil_cutter", FieldValue::Length(8.0));
    s.set_field("f_frm_corner", FieldValue::Length(4.0));
    s.set_field("f_frm_left", FieldValue::Length(0.0));
    s.set_field("f_frm_ridge", FieldValue::Length(0.05));
    let moves = written(&mut s);
    let cuts = moves.iter().filter(|m| matches!(m, Move::Line { .. }));
    assert!(cuts.count() > 100);
}

#[test]
fn a_flat_cutter_has_no_ridge_and_a_short_one_meets_the_part_with_its_holder() {
    let mut s = slanted();
    assert!(s.run("make_form_program"));
    click_face(&mut s, DVec3::new(20.0, 20.0, 0.0), false);
    s.set_field("f_frm_kind", choice(1));
    s.set_field("f_frm_corner", FieldValue::Length(0.0));
    s.press("f_frm_compute");
    let said = s.field_text("f_tpa_said");
    assert!(said.contains("no ridge"), "{said}");
    s.set_field("f_frm_kind", choice(0));
    s.set_field("f_frm_holder", FieldValue::Length(40.0));
    s.set_field("f_frm_sticks", FieldValue::Length(10.0));
    s.press("f_frm_compute");
    let said = s.field_text("f_tpa_said");
    assert!(said.contains("holder would stand"), "{said}");
    s.press("f_tpa_write");
    assert_eq!(s.error, Some("err_tpa_hits"));
    assert!(s.cx.file_request.is_none());
}

/// The side at x 0 looks up on a turned table: the program turns it first.
#[test]
fn a_side_is_turned_to_the_tool_before_it_is_cut() {
    let mut s = slanted();
    assert!(s.run("make_form_program"));
    click_face(&mut s, DVec3::new(0.0, 20.0, 10.0), false);
    s.set_field("f_frm_lies", choice(0));
    s.set_field("f_tab_on", FieldValue::Bool(true));
    s.set_field("f_mil_cutter", FieldValue::Length(10.0));
    let moves = written(&mut s);
    let turns = moves.iter().filter_map(|m| match m {
        Move::Turn { tilt, turn } => Some([tilt.to_degrees(), turn.to_degrees()]),
        _ => None,
    });
    let turns: Vec<[f64; 2]> = turns.collect();
    assert_eq!(turns.len(), 1);
    let [tilt, turn] = turns[0];
    // -x to the tool: C -90 with A 90, or C 90 with A -90.
    assert!((tilt.abs() - 90.0).abs() < 1e-3 && (turn + tilt).abs() < 1e-3);
    assert!(matches!(moves[2], Move::Rapid(p) if p.z > 0.0));
    // It tilts to the one side only by 30 degrees.
    assert!(tilt < 0.0);
}

/// Kept with the part a path comes back with its faces to keep away from.
#[test]
fn a_kept_path_has_its_faces_to_keep_away_from() {
    let mut s = slanted();
    assert!(s.run("make_form_program"));
    click_face(&mut s, DVec3::new(20.0, 20.0, 0.0), false);
    s.set_field("f_frm_kind", choice(1));
    s.set_field("f_mil_cutter", FieldValue::Length(8.0));
    s.set_field("f_frm_corner", FieldValue::Length(4.0));
    let slot = FieldValue::Slot {
        filled: None,
        active: true,
    };
    s.set_field("f_frm_away", slot);
    click_face(&mut s, DVec3::new(54.0, 20.0, 14.0), false);
    s.press("f_frm_compute");
    let said = s.field_text("f_tpa_said");
    s.set_field_text("f_tpa_name", "Top");
    s.ok();
    let kept = s.cx.doc.state.shop.paths.clone();
    assert_eq!(kept.len(), 1, "{said}");
    assert_eq!((kept[0].name.as_str(), kept[0].away.len()), ("Top", 1));
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None));
    assert_eq!(t.cx.doc.state.shop.paths, kept);
    // Another run in between; the list brings the kept one back.
    assert!(s.run("make_form_program"));
    s.set_field("f_mil_cutter", FieldValue::Length(3.0));
    s.ok();
    assert!(s.run("make_path_list"));
    s.press("f_pal_open");
    assert_eq!(s.active_id(), Some("make_form_program"));
    s.press("f_frm_compute");
    assert_eq!(s.field_text("f_tpa_said"), said);
    s.ok();
    assert_eq!(s.cx.doc.state.shop.paths, kept);
}
