// SPDX-License-Identifier: AGPL-3.0-or-later
//! Print Plate, driven through the session like a user (docs/design/
//! additive.md, "The plate").

use crate::command::FileRequest;
use crate::parts;
use crate::session::Session;
use crate::steps::*;

/// The file the window asks to be stored: its ending and its bytes.
fn file(s: &mut Session) -> (&'static str, Vec<u8>) {
    let asked = s.cx.file_request.take();
    let Some(FileRequest::Export {
        extension, bytes, ..
    }) = asked
    else {
        panic!("no file");
    };
    (extension, bytes)
}

#[test]
fn an_empty_part_has_nothing_to_lay() {
    let mut s = Session::new();
    parts::run(&mut s, "make_plate");
    assert_eq!(s.error, None);
    assert!(s.field_text("f_plate_said").contains("nothing"));
    s.press("f_plate_save");
    assert!(s.cx.file_request.is_none());
    s.ok();
    assert_eq!(s.active_id(), None);
}

#[test]
fn copies_go_on_as_few_plates_as_they_need() {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (50.0, 30.0)], "pad", 10.0, false);
    parts::run(&mut s, "make_plate");
    assert_eq!(s.error, None);
    // 220 by 220, parts 5 apart and 5 from the edge: 3 by 6 have room as
    // drawn and 3 more turned beside them, 21; by the area no more than 24.
    for (count, plates) in [("12", 1), ("40", 2), ("60", 3)] {
        s.set_field_text("f_plate_parts[#0,#1]", count);
        assert_eq!(s.error, None);
        assert_eq!(s.list_rows("f_plate_plates").len(), plates, "{count}");
    }
    s.set_field_text("f_plate_parts[#0,#1]", "2");
    s.press("f_plate_save");
    assert_eq!(s.error, None);
    let (extension, bytes) = file(&mut s);
    assert_eq!(extension, "3mf");
    // The package is not packed: the model can be read in it.
    let text = String::from_utf8_lossy(&bytes);
    assert_eq!(text.matches("<item ").count(), 2);
    assert_eq!(text.matches("<object ").count(), 1);
    s.press("f_plate_save_stl");
    let (extension, bytes) = file(&mut s);
    assert_eq!(extension, "stl");
    // Two boxes of twelve triangles.
    assert_eq!(bytes.len(), 84 + 50 * 24);
}

#[test]
fn a_part_that_tips_is_told_and_a_way_up_is_typed() {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (4.0, 4.0)], "pad", 60.0, false);
    parts::run(&mut s, "make_plate");
    // atan(2 / 30) = 3.8 degrees.
    let said = s.field_text("f_plate_said");
    assert!(said.contains("tips"), "{said}");
    s.set_field_text("f_plate_parts[#0,#2]", "sideways");
    assert_eq!(s.error, Some("err_plate_up"));
    s.set_field_text("f_plate_parts[#0,#2]", "+X");
    let said = s.field_text("f_plate_said");
    assert!(!said.contains("tips"), "{said}");
    // Standing again on its best side.
    s.set_field_text("f_plate_parts[#0,#2]", "+Z");
    s.press("f_plate_best");
    assert_eq!(s.error, None);
    // A brim is an object of its own beside the part.
    parts::choose(&mut s, "f_plate_foot", "plate_foot_brim");
    s.press("f_plate_save");
    let (_, bytes) = file(&mut s);
    let text = String::from_utf8_lossy(&bytes);
    assert_eq!(text.matches("type=\"support\"").count(), 1);
    s.ok();
    assert_eq!((s.active_id(), s.error), (None, None));
}

#[test]
fn supports_go_with_their_part() {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (30.0, 10.0)], "pad", 8.0, false);
    from_rectangle(&mut s, [(5.0, -5.0), (25.0, 15.0)], "pocket", 6.0, true);
    parts::run(&mut s, "make_supports");
    parts::ok(&mut s, "supports");
    parts::run(&mut s, "make_plate");
    assert_eq!(s.error, None);
    // One row, though the part shows two shapes; its way up is the supports'.
    s.set_field_text("f_plate_parts[#0,#2]", "+X");
    assert_eq!(s.error, Some("err_plate_held"));
    s.press("f_plate_save");
    let (_, bytes) = file(&mut s);
    let text = String::from_utf8_lossy(&bytes);
    assert_eq!(text.matches("<item ").count(), 1);
    assert_eq!(text.matches("type=\"support\"").count(), 1);
}
