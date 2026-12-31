// SPDX-License-Identifier: AGPL-3.0-or-later
//! A rectangular pattern along a curve (docs/design/part-options.md §4):
//! blocks set along an arc and round a circle.

use crate::command::FieldValue;
use crate::parts::*;
use crate::session::Session;

/// A 2 x 6 x 10 block with its middle at (30, 0).
fn block(s: &mut Session) {
    sketch_on(s, "xy plane");
    rectangle(s, v2(29.0, -3.0), v2(31.0, 3.0));
    let sketch = exit(s);
    pad(s, sketch, 10.0);
}

/// The course: a circle of radius 30 about the origin.
fn ring(s: &mut Session) -> crate::doc::FeatureId {
    sketch_on(s, "xy plane");
    circle(s, v2(0.0, 0.0), 30.0);
    exit(s)
}

fn start(s: &mut Session, course: crate::doc::FeatureId) {
    let block = id(s, "Pad.1");
    s.click_empty();
    s.click(block, false);
    run(s, "rect_pattern");
    activate_box(s, "f_pat_reference1");
    s.click(course, false);
}

#[test]
fn blocks_go_round_a_whole_circle() {
    for follow in [false, true] {
        let mut s = Session::new();
        block(&mut s);
        let course = ring(&mut s);
        start(&mut s, course);
        choose(&mut s, "f_pat_mode1", "pat_mode_whole_curve");
        integer(&mut s, "f_pat_instances1", 4);
        flag(&mut s, "f_pat_follow1", follow);
        ok(&mut s, "pattern round a circle");
        assert_eq!(errors(&s), Vec::new());
        let body = id(&s, "PartBody");
        assert_valid(&s, body);
        assert_volume(&s, body, 4.0 * 120.0, 1e-9);
        // The blocks above and below the origin lie across when they turn.
        let top = if follow { 31.0 } else { 33.0 };
        let (lo, hi) = (v3(-31.0, -top, 0.0), v3(31.0, top, 10.0));
        assert_box(&s, body, lo, hi, 1e-6);
        let back = reopen(&s);
        assert_box(&back, body, lo, hi, 1e-6);
    }
}

#[test]
fn pegs_turn_round_an_arc() {
    let mut s = Session::new();
    block(&mut s);
    let course = ring(&mut s);
    start(&mut s, course);
    choose(&mut s, "f_pat_mode1", "pat_mode_instances_spacing");
    integer(&mut s, "f_pat_instances1", 3);
    // A quarter of the circle between two.
    length(&mut s, "f_pat_spacing1", 15.0 * std::f64::consts::PI);
    flag(&mut s, "f_pat_follow1", true);
    ok(&mut s, "pattern by spacing");
    let body = id(&s, "PartBody");
    assert_volume(&s, body, 3.0 * 120.0, 1e-9);
    let (_, hi) = bbox(solid(&s, body));
    let (lo, _) = bbox(solid(&s, body));
    println!("box {lo} {hi}");
    // At 0, 90 and 180 degrees, whichever way the circle runs.
    assert!((hi.x - 31.0).abs() < 1e-6 && (lo.x + 31.0).abs() < 1e-6);
    assert!((hi.y - lo.y - 34.0).abs() < 1e-6);
}

#[test]
fn a_curve_that_is_too_short_says_so() {
    let mut s = Session::new();
    block(&mut s);
    sketch_on(&mut s, "xy plane");
    line(&mut s, v2(30.0, 0.0), v2(30.0, 50.0));
    let course = exit(&mut s);
    start(&mut s, course);
    choose(&mut s, "f_pat_mode1", "pat_mode_instances_spacing");
    integer(&mut s, "f_pat_instances1", 4);
    length(&mut s, "f_pat_spacing1", 20.0);
    assert!(try_ok(&mut s).is_err());
    assert_eq!(s.error, Some("err_pattern_past_end"));
    length(&mut s, "f_pat_spacing1", 15.0);
    ok(&mut s, "pattern on a line");
    let body = id(&s, "PartBody");
    assert_box(&s, body, v3(29.0, -3.0, 0.0), v3(31.0, 48.0, 10.0), 1e-6);
}

#[test]
fn a_plane_has_no_whole_length() {
    let mut s = Session::new();
    block(&mut s);
    let plane = id(&s, "yz plane");
    start(&mut s, plane);
    assert!(!has_row(&s, "f_pat_follow1"));
    choose(&mut s, "f_pat_mode1", "pat_mode_whole_curve");
    assert!(try_ok(&mut s).is_err());
    assert_eq!(s.error, Some("err_pattern_whole_curve"));
    s.set_field("f_pat_reversed1", FieldValue::Bool(true));
}
