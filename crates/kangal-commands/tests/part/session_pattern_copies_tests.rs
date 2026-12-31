// SPDX-License-Identifier: AGPL-3.0-or-later
//! Copies that are not all equal, places of their own and copies that miss
//! (docs/design/pattern-copies.md), with volumes worked out by hand.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::parts::*;
use crate::session::Session;
use std::f64::consts::PI;

fn body(s: &Session) -> FeatureId {
    id(s, "PartBody")
}

/// A plate from the origin, `z` thick.
fn plate(s: &mut Session, x: f64, y: f64, z: f64) {
    sketch_on(s, "xy plane");
    rectangle(s, v2(0.0, 0.0), v2(x, y));
    let sketch = exit(s);
    pad(s, sketch, z);
}

/// A round pocket through the plate.
fn bore(s: &mut Session, x: f64, y: f64, r: f64) -> FeatureId {
    sketch_on(s, "xy plane");
    circle(s, v2(x, y), r);
    let sketch = exit(s);
    // The sketch lies under the plate: a pocket goes down by itself.
    start_on(s, "pocket", sketch);
    flag(s, "f_reversed", true);
    choose(s, "f_type", "lt_up_to_last");
    ok(s, "bore");
    last(s)
}

/// A rectangular pattern of `object` along x.
fn along_x(s: &mut Session, object: FeatureId, n: i64, spacing: f64) {
    s.click_empty();
    s.click(object, false);
    run(s, "rect_pattern");
    choose(s, "f_pat_mode1", "pat_mode_instances_spacing");
    integer(s, "f_pat_instances1", n);
    length(s, "f_pat_spacing1", spacing);
    activate_box(s, "f_pat_reference1");
    click_named(s, "yz plane");
}

/// Clicks the size whose row in the list ends with `end`.
fn choose_size(s: &mut Session, end: &str) {
    let rows = s.list_rows("f_pat_sizes");
    let rows: Vec<String> = rows.iter().map(|r| s.list_row_text(r)).collect();
    let at = rows.iter().position(|r| r.contains(end));
    let at = at.unwrap_or_else(|| panic!("no size {end} in {rows:?}"));
    let list = FieldValue::List {
        rows: rows.len(),
        selected: Some(at),
    };
    s.set_field("f_pat_sizes", list);
}

/// Bosses of diameter 6, 10, 12 and 14 high.
#[test]
fn pegs_grow_by_a_step() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(0.0, 0.0), 3.0);
    let sketch = exit(&mut s);
    let peg = pad(&mut s, sketch, 10.0);
    along_x(&mut s, peg, 3, 20.0);
    choose_size(&mut s, "= 10");
    choose(&mut s, "f_pat_size_way", "size_by");
    length(&mut s, "f_pat_size_by", 2.0);
    ok(&mut s, "growing pattern");
    let expected = PI * 9.0 * 36.0;
    assert_volume(&s, body(&s), expected, 1e-9);
    assert_box(&s, body(&s), v3(-3.0, -3.0, 0.0), v3(43.0, 3.0, 14.0), 1e-6);
    assert_volume(&reopen(&s), body(&s), expected, 1e-9);
    // The same sizes as a list and as a formula.
    let made = last(&s);
    for (way, row, text) in [
        ("size_list", "f_pat_size_list", "12; 14"),
        ("size_formula", "f_pat_size_formula", "v0 + 2 mm * k"),
    ] {
        s.activate(made);
        choose_size(&mut s, "= 10");
        choose(&mut s, "f_pat_size_way", way);
        s.set_field_text(row, text);
        ok(&mut s, way);
        assert_volume(&s, body(&s), expected, 1e-9);
    }
}

/// Spacings 10, 12 and 14.
#[test]
fn a_spacing_grows() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(0.0, 0.0), 2.0);
    let sketch = exit(&mut s);
    let peg = pad(&mut s, sketch, 10.0);
    along_x(&mut s, peg, 4, 10.0);
    choose(&mut s, "f_pat_stretch1", "stretch_by");
    length(&mut s, "f_pat_stretch_by1", 2.0);
    ok(&mut s, "growing spacing");
    assert_box(&s, body(&s), v3(-2.0, -2.0, 0.0), v3(38.0, 2.0, 10.0), 1e-6);
}

/// Bores of diameter 8 from x = 10, 15.5 apart, in a plate 100 long and 5
/// thick: the seventh is only a sliver, the eighth misses.
#[test]
fn holes_that_miss_are_named_or_left_out() {
    let mut s = Session::new();
    plate(&mut s, 100.0, 40.0, 5.0);
    let first = bore(&mut s, 10.0, 20.0, 4.0);
    along_x(&mut s, first, 8, 15.5);
    choose(&mut s, "f_pat_on_miss", "miss_name");
    let left = 20000.0 - 6.0 * 251.327412 - 18.132470;
    ok(&mut s, "named");
    let made = last(&s);
    assert_eq!(s.cx.build.error(made), Some("warn_pattern_misses"));
    assert_volume(&s, body(&s), left, 1e-7);
    s.activate(made);
    choose(&mut s, "f_pat_on_miss", "miss_fail");
    assert!(try_ok(&mut s).is_err());
    choose(&mut s, "f_pat_on_miss", "miss_remove");
    ok(&mut s, "without those that miss");
    assert_volume(&s, body(&s), left, 1e-7);
}

/// 100 x 50, a bore of diameter 6 at (5, 5), steps of 10: 10 x 5 places
/// whose middles keep 5 from the edges.
#[test]
fn a_face_is_filled_with_holes() {
    let mut s = Session::new();
    plate(&mut s, 100.0, 50.0, 10.0);
    let first = bore(&mut s, 5.0, 5.0, 3.0);
    s.click_empty();
    s.click(first, false);
    run(&mut s, "user_pattern");
    choose(&mut s, "f_up_from", "up_from_face");
    activate_box(&mut s, "f_up_on");
    click_face(&mut s, v3(50.0, 25.0, 10.0), false);
    length(&mut s, "f_up_step", 10.0);
    length(&mut s, "f_up_border", 5.0);
    flag(&mut s, "f_up_to_middle", true);
    ok(&mut s, "filled face");
    let expected = 50000.0 - 50.0 * PI * 90.0;
    assert_volume(&s, body(&s), expected, 1e-9);
    assert_volume(&reopen(&s), body(&s), expected, 1e-9);
}

#[test]
fn a_table_places_the_copies() {
    let mut s = Session::new();
    plate(&mut s, 100.0, 50.0, 10.0);
    let first = bore(&mut s, 10.0, 10.0, 3.0);
    s.click_empty();
    s.click(first, false);
    run(&mut s, "user_pattern");
    choose(&mut s, "f_up_from", "up_from_table");
    assert!(try_ok(&mut s).is_err(), "an empty table gives no place");
    s.set_field_text("f_up_table", "x,y\n30,10\n50,10\nabc,10\n70,10\n90,40\n");
    ok(&mut s, "places from a table");
    assert_eq!(s.cx.build.error(last(&s)), Some("warn_pattern_rows"));
    let expected = 50000.0 - 5.0 * PI * 90.0;
    assert_volume(&s, body(&s), expected, 1e-9);
}

/// A block 20 x 20 x 10 and its shell, 2 thick and open on top, copied 30
/// further: two cells of 4000 - 16 x 16 x 8.
#[test]
fn a_pad_and_its_shell_are_copied_together() {
    let mut s = Session::new();
    plate(&mut s, 20.0, 20.0, 10.0);
    let block = last(&s);
    s.click_empty();
    click_face(&mut s, v3(10.0, 10.0, 10.0), false);
    run(&mut s, "shell");
    length(&mut s, "f_shell_inside", 2.0);
    ok(&mut s, "shell");
    let shell = last(&s);
    s.click_empty();
    s.click(block, false);
    s.click(shell, true);
    run(&mut s, "rect_pattern");
    choose(&mut s, "f_pat_mode1", "pat_mode_instances_spacing");
    integer(&mut s, "f_pat_instances1", 2);
    length(&mut s, "f_pat_spacing1", 30.0);
    activate_box(&mut s, "f_pat_reference1");
    click_named(&mut s, "yz plane");
    ok(&mut s, "two cells");
    assert_volume(&s, body(&s), 2.0 * 1952.0, 1e-9);
}
