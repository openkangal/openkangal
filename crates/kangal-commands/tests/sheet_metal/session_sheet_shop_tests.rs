// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables of the shop at work on a sheet: measured bends decide its flat
//! size, stay with the part, and give a hem that is pressed shut its length.

use super::sheet_corner_tests::click_edge;
use super::sheet_options_tests::plate;
use crate::command::{FieldValue, FileRequest};
use crate::session::Session;
use glam::DVec3;

// As `plate` makes it.
const T: f64 = 2.0;

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} vs {b}");
}

fn choose(s: &mut Session, key: &'static str, selected: usize) {
    let rows = s.dialog().expect("the dialog is open");
    let options = rows.iter().find_map(|f| match f.value {
        FieldValue::Choice { options, .. } if f.key == key => Some(options),
        _ => None,
    });
    let options = options.unwrap_or_else(|| panic!("no list {key}"));
    s.set_field(key, FieldValue::Choice { options, selected });
}

fn has(s: &Session, key: &str) -> bool {
    s.dialog().is_some_and(|d| d.iter().any(|f| f.key == key))
}

/// Opens Shop Values at the measured bends.
fn bends(s: &mut Session) {
    s.click_empty();
    assert!(s.run("make_shop"));
    choose(s, "f_make_which", 2);
}

fn flat(s: &Session) -> [f64; 2] {
    let body = s.cx.build.shapes[0].feature;
    let e = s.flat_pattern(body).expect("a flat pattern").extent();
    [e.x, e.y]
}

/// An angle of a plate 100 by 40 and a wall 20 high, outside.
fn angle(s: &mut Session) {
    plate(s, 100.0, 40.0, 0);
    s.click_empty();
    assert!(s.run("sm_wall_on_edge"));
    click_edge(s, DVec3::new(100.0, 0.0, T), DVec3::new(100.0, 40.0, T));
    s.set_field("f_sm_wall_on_edge_height", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.error, None);
}

#[test]
fn measured_bends_decide_the_flat_size_and_stay_with_the_part() {
    let mut s = Session::new();
    angle(&mut s);
    // Read from a spreadsheet: radius 3 in 2 mm, 4.2 off the two legs.
    bends(&mut s);
    s.press("f_make_rows_read");
    assert!(matches!(
        s.cx.file_request.take(),
        Some(FileRequest::Text { .. })
    ));
    let text = "material,thickness,radius,angle,deduction\nS235,2,3,90,4.2\n";
    s.text_file("f_make_table_file", "bends.csv", text);
    assert_eq!(s.sheet("f_make_rows").rows.len(), 1);
    s.ok();
    assert_eq!(s.error, None);
    // Nothing changed yet: the part takes them when it is told to.
    s.click_empty();
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_table", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    close(flat(&s)[0], 120.0 - 4.2);

    // The shop measures again; the part stays as it is and says so.
    bends(&mut s);
    s.set_field_text("f_make_rows[#0, #6]", "4");
    assert_eq!(s.error, None);
    s.ok();
    close(flat(&s)[0], 115.8);
    s.click_empty();
    assert!(s.run("sm_parameters"));
    assert!(has(&s, "f_sm_table_take"));
    let said = s.field_text("f_sm_table_changed");
    assert!(
        said.contains("115.800") && said.contains("116.000"),
        "{said}"
    );
    s.press("f_sm_table_take");
    assert!(!has(&s, "f_sm_table_take"));
    s.ok();
    close(flat(&s)[0], 116.0);
    assert!(s.run("undo"));
    close(flat(&s)[0], 115.8);

    // Opened where there is no such shop it is the same.
    let text = s.cx.doc.to_json_at(None);
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    close(flat(&t)[0], 115.8);

    // The flat pattern says who decided.
    s.click_empty();
    assert!(s.run("sm_flat_dxf"));
    let said = s.field_text("f_sm_dxf_factors");
    assert!(said.starts_with("1 x K 0.3462"), "{said}");
    s.cancel();
}

#[test]
fn a_bend_without_a_row_is_refused_until_the_part_may_decide() {
    let mut s = Session::new();
    angle(&mut s);
    let whole = flat(&s)[0];
    bends(&mut s);
    s.press("f_make_row_add");
    // An unfinished row is not kept.
    s.ok();
    assert_eq!(s.error, Some("err_make_row"));
    for (column, text) in [(2, "2"), (3, "3"), (4, "45"), (6, "1")] {
        s.set_field_text(&format!("f_make_rows[#0, #{column}]"), text);
        assert_eq!(s.error, None, "{column}");
    }
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_table", FieldValue::Bool(true));
    s.ok();
    let errors: Vec<_> = s.cx.build.errors.iter().map(|e| e.1).collect();
    assert!(errors.contains(&"err_sm_table_beyond"), "{errors:?}");
    s.click_empty();
    assert!(s.run("sm_parameters"));
    choose(&mut s, "f_sm_table_outside", 1);
    s.ok();
    assert_eq!(s.cx.build.errors, vec![]);
    close(flat(&s)[0], whole);
}

#[test]
fn a_hem_pressed_shut_asks_for_its_length() {
    let mut s = Session::new();
    plate(&mut s, 100.0, 40.0, 0);
    s.click_empty();
    assert!(s.run("sm_hem"));
    click_edge(
        &mut s,
        DVec3::new(100.0, 0.0, T),
        DVec3::new(100.0, 40.0, T),
    );
    s.set_field("f_sm_flange_length", FieldValue::Length(10.0));
    s.set_field("f_sm_flange_own_radius", FieldValue::Bool(true));
    s.set_field("f_sm_flange_radius", FieldValue::Length(0.05));
    s.refresh();
    assert!(has(&s, "f_sm_flange_state"), "the window says it");
    s.ok();
    assert_eq!(s.error, None);
    let hem = s.cx.committed.expect("the hem");
    assert_eq!(s.cx.build.error(hem), Some("warn_sm_bend_length"));
    bends(&mut s);
    s.press("f_make_row_add");
    choose_way(&mut s, "Length");
    for (column, text) in [(2, "2"), (3, "0"), (4, "180"), (6, "0.86")] {
        s.set_field_text(&format!("f_make_rows[#0, #{column}]"), text);
        assert_eq!(s.error, None, "{column}");
    }
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    assert!(s.run("sm_parameters"));
    s.set_field("f_sm_table", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.cx.build.errors, vec![]);
    close(flat(&s)[0], 100.0 + 0.86 + 10.0);
}

fn choose_way(s: &mut Session, way: &str) {
    s.set_field_text("f_make_rows[#0, #5]", way);
    assert_eq!(s.error, None);
}
