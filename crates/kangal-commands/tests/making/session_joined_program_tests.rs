// SPDX-License-Identifier: AGPL-3.0-or-later
//! One Program of Kept Paths, driven through the session like a user
//! (docs/design/tool-paths.md, "One program of several paths").

use crate::command::{FieldValue, FileRequest};
use crate::parts::{self, click_face};
use crate::session::Session;
use crate::steps::*;
use glam::DVec3;
use kangal_paths::moves::Move;
use kangal_paths::reader::read;

const TOP: DVec3 = DVec3::new(5.0, 5.0, 10.0);

fn choice(selected: usize) -> FieldValue {
    let options = &[];
    FieldValue::Choice { options, selected }
}

fn row(s: &Session, i: usize) -> String {
    s.list_rows("f_joi_list")[i].text.clone().unwrap()
}

fn click_row(s: &mut Session, i: usize) {
    let selected = Some(i);
    s.set_field("f_joi_list", FieldValue::List { rows: 0, selected });
}

/// 100 x 60 x 10 with two holes of 8: first 2 mm above it are cut off, then it
/// is drilled.
#[test]
fn two_kept_paths_become_one_program() {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (100.0, 60.0)], "pad", 10.0, false);
    for x in [20.0, 80.0] {
        parts::hole(&mut s, DVec3::new(x, 30.0, 10.0), |s| {
            s.set_field("f_hole_diameter", FieldValue::Length(8.0));
        });
        s.click_empty();
    }
    assert!(s.run("make_mill_program"));
    click_face(&mut s, TOP, false);
    s.set_field("f_mil_kind", choice(4));
    s.set_field("f_mil_raw", FieldValue::Length(2.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.run("make_drill_program"));
    click_face(&mut s, TOP, false);
    s.ok();
    assert_eq!(s.cx.doc.state.shop.paths.len(), 2);

    let remembered = s.cx.memory.rows.clone();
    let depth = s.cx.doc.undo_depth();
    assert!(s.run("make_joined_program"));
    assert_eq!(s.cx.memory.rows, remembered);
    let said = s.field_text("f_joi_said");
    assert!(said.contains("Not proved"), "{said}");
    // 100 x 60 x 2, whatever is drilled later.
    assert!(row(&s, 0).contains("12000"), "{}", row(&s, 0));
    // Metal higher than the paths were made for: the first cut goes as much deeper, and
    // nothing of it is left in the way of the drill.
    s.set_field("f_joi_above", FieldValue::Length(60.0));
    let said = s.field_text("f_joi_said");
    assert!(said.contains("so much deeper"), "{said}");
    assert!(!said.contains("through metal"), "{said}");
    // Without that cut the drill travels through it: told, and nothing is saved.
    click_row(&mut s, 0);
    let said = s.field_text("f_joi_said");
    assert!(said.contains("through metal"), "{said}");
    s.press("f_tpa_write");
    assert!(s.cx.file_request.is_none());
    click_row(&mut s, 0);
    s.set_field("f_joi_above", FieldValue::Length(2.0));
    assert!(!s.field_text("f_joi_said").contains("deeper"));

    s.press("f_tpa_write");
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no file: {}", s.field_text("f_joi_said"));
    };
    let moves = read(std::str::from_utf8(&bytes).unwrap()).expect("it reads back");
    let tools: Vec<(usize, u32)> = (moves.iter().enumerate())
        .filter_map(|(i, m)| match m {
            Move::Tool { number, .. } => Some((i, *number)),
            _ => None,
        })
        .collect();
    assert_eq!(tools.iter().map(|t| t.1).collect::<Vec<_>>(), [1, 2]);
    let is_hole = |m: &Move| matches!(m, Move::Hole { .. });
    assert_eq!(moves[tools[1].0..].iter().filter(|m| is_hole(m)).count(), 2);
    assert!(!moves[..tools[1].0].iter().any(is_hole));
    assert_eq!(s.cx.doc.undo_depth(), depth);
}

#[test]
fn a_path_with_another_zero_is_refused_until_it_is_left_out() {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (100.0, 60.0)], "pad", 10.0, false);
    for zero in [0, 1] {
        assert!(s.run("make_mill_program"));
        click_face(&mut s, TOP, false);
        s.set_field("f_tpa_zero", choice(zero));
        s.ok();
        assert_eq!(s.error, None);
    }
    assert_eq!(s.cx.doc.state.shop.paths.len(), 2);
    assert!(s.run("make_joined_program"));
    let said = s.field_text("f_joi_said");
    assert!(said.contains("another zero"), "{said}");
    click_row(&mut s, 1);
    let said = s.field_text("f_joi_said");
    assert!(said.contains("Not proved"), "{said}");
}

#[test]
fn a_touch_program_is_told_for_one_kind_of_control() {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (100.0, 60.0)], "pad", 10.0, false);
    let depth = s.cx.doc.undo_depth();
    assert!(s.run("make_touch_program"));
    let said = s.field_text("f_tou_said");
    assert!(
        said.contains("G38.2") && said.contains("Not proved"),
        "{said}"
    );
    s.set_field("f_tou_x", FieldValue::Length(25.0));
    // A ball that is not free where it starts at a corner is refused.
    s.set_field("f_tou_kind", choice(2));
    s.set_field("f_tou_beside", FieldValue::Length(2.0));
    assert!(s.field_text("f_tou_said").contains("do not fit"));
    s.set_field("f_tou_kind", choice(0));
    s.press("f_tpa_write");
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no file: {:?}", s.error);
    };
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(text.matches("G38.2 ").count(), 8, "{text}");
    assert!(text.contains("G10 L20 P1 X25.0000"), "{text}");
    assert_eq!(s.cx.doc.undo_depth(), depth);
}
