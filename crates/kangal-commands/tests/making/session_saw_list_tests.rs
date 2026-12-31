// SPDX-License-Identifier: AGPL-3.0-or-later
//! Saw List, driven like a user (docs/design/frame.md): a gate of four equal bars, its
//! table and the stock it takes.

use crate::command::FileRequest;
use crate::parts;
use crate::session::Session;
use glam::DVec2;

fn gate() -> Session {
    let mut s = Session::new();
    parts::sketch_on(&mut s, "xy plane");
    parts::rectangle(&mut s, DVec2::ZERO, DVec2::new(950.0, 950.0));
    let lines = parts::exit(&mut s);
    s.click_empty();
    parts::run(&mut s, "bar_frame");
    s.click(lines, false);
    parts::choose(&mut s, "f_frame_size", "50x50x3");
    parts::ok(&mut s, "frame");
    s.click_empty();
    s
}

#[test]
fn equal_bars_are_one_row_and_go_on_stock() {
    let mut s = gate();
    parts::run(&mut s, "make_saw_list");
    assert_eq!(s.error, None);
    let rows = s.list_rows("f_saw_bars");
    assert_eq!(rows.len(), 1);
    let text = rows[0].text.clone().unwrap();
    assert!(text.contains("1000") && text.contains("45"), "{text}");
    parts::length(&mut s, "f_saw_stock", 3003.0);
    parts::length(&mut s, "f_saw_width", 3.0);
    // Three of 1000 with two cuts go into 3006, not into 3003: two in each stock.
    let said = s.field_text("f_saw_said");
    assert!(
        said.contains("2 stocks") && said.contains("not possible"),
        "{said}"
    );
    parts::length(&mut s, "f_saw_stock", 4100.0);
    let said = s.field_text("f_saw_said");
    assert!(said.contains("1 stocks"), "{said}");
    s.press("f_saw_save_bars");
    let Some(FileRequest::Export {
        bytes, extension, ..
    }) = s.cx.file_request.take()
    else {
        panic!("no file");
    };
    assert_eq!(extension, "csv");
    assert_eq!(String::from_utf8(bytes).unwrap().lines().count(), 2);
}

#[test]
fn a_part_without_a_frame_says_so() {
    let mut s = Session::new();
    parts::run(&mut s, "make_saw_list");
    assert_eq!(s.error, None);
    assert!(s.field_text("f_saw_said").contains("no frame"));
}
