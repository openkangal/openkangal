// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ends of Pad and Pocket (docs/design/extrude-ends.md): a beginning away
//! from the sketch, the whole length of a mirrored extent, an end at a point,
//! slanted extrusions up to faces, stepped floors with an offset, and what is
//! outside the outline.

use crate::doc::FeatureId;
use crate::parts::*;
use crate::session::Session;
use std::f64::consts::PI;

const NEAR: f64 = 1e-6;

fn sketch_rect(s: &mut Session, x: f64, y: f64) -> FeatureId {
    sketch_on(s, "xy plane");
    rectangle(s, v2(0.0, 0.0), v2(x, y));
    exit(s)
}

fn body(s: &Session) -> FeatureId {
    let body = id(s, "PartBody");
    assert_valid(s, body);
    body
}

#[test]
fn a_pad_begins_away_from_its_sketch() {
    let mut s = Session::new();
    let sk = sketch_rect(&mut s, 30.0, 20.0);
    start_on(&mut s, "pad", sk);
    length(&mut s, "f_length", 20.0);
    length(&mut s, "f_extrude_begin", 10.0);
    ok(&mut s, "pad");
    assert_volume(&s, body(&s), 12000.0, NEAR);
    let (lo, hi) = (v3(0.0, 0.0, 10.0), v3(30.0, 20.0, 30.0));
    assert_box(&s, body(&s), lo, hi, 1e-6);
    assert_box(&reopen(&s), body(&s), lo, hi, 1e-6);
}

#[test]
fn a_mirrored_length_is_that_of_each_side_or_of_both() {
    let mut s = Session::new();
    let sk = sketch_rect(&mut s, 30.0, 20.0);
    start_on(&mut s, "pad", sk);
    flag(&mut s, "f_mirrored", true);
    length(&mut s, "f_length", 40.0);
    assert_eq!(s.field_text("f_extrude_sum"), "80 mm: 40 + 40");
    choose(&mut s, "f_extrude_whole", "ew_both_sides");
    assert_eq!(s.field_text("f_extrude_sum"), "40 mm: 20 + 20");
    ok(&mut s, "pad");
    let (lo, hi) = (v3(0.0, 0.0, -20.0), v3(30.0, 20.0, 20.0));
    assert_box(&s, body(&s), lo, hi, 1e-6);
}

#[test]
fn a_pad_ends_at_the_height_of_a_point() {
    let mut s = Session::new();
    // A post whose corners stand 17 high.
    let post = sketch_rect(&mut s, 10.0, 10.0);
    pad(&mut s, post, 17.0);
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(50.0, 0.0), v2(60.0, 10.0));
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    choose(&mut s, "f_type", "lt_up_to_point");
    activate_box(&mut s, "f_limit_point");
    click_vertex(&mut s, v3(10.0, 10.0, 17.0), false);
    ok(&mut s, "up to the point");
    assert_volume(&s, body(&s), 3400.0, NEAR);
    let hi = v3(60.0, 10.0, 17.0);
    assert_box(&s, body(&s), v3(0.0, 0.0, 0.0), hi, 1e-6);
}

/// A line from the origin along (1, 0, 1).
fn slanted_line(s: &mut Session) -> FeatureId {
    let points = [0.0, 1.0].map(|at| {
        s.click_empty();
        run(s, "ref_point");
        for key in ["f_pt_x", "f_pt_z"] {
            length(s, key, at);
        }
        ok(s, "point");
        last(s)
    });
    s.click_empty();
    run(s, "ref_line");
    for p in points {
        s.click(p, false);
    }
    ok(s, "line");
    last(s)
}

/// What a 10 x 10 bar leaning 45 degrees from the xy plane adds, up to the
/// plane turned by `turn` degrees about y that is 20 above the origin.
fn leaning_bar(turn: f64) -> f64 {
    let mut s = Session::new();
    let rise = turn.to_radians().tan();
    // A roof far above the bar whose underside is the limit.
    sketch_on(&mut s, "zx plane");
    let p = plane(&s);
    let z = |x: f64| 20.0 + x * rise;
    let pts = [
        v3(-20.0, 0.0, z(-20.0)),
        v3(80.0, 0.0, z(80.0)),
        v3(80.0, 0.0, z(80.0) + 5.0),
        v3(-20.0, 0.0, z(-20.0) + 5.0),
    ];
    let pts: Vec<_> = pts.iter().map(|q| p.project(*q)).collect();
    polygon(&mut s, &pts);
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    flag(&mut s, "f_mirrored", true);
    length(&mut s, "f_length", 40.0);
    ok(&mut s, "roof");
    let roof = volume(&s, body(&s));
    let way = slanted_line(&mut s);
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(10.0, 10.0));
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    activate_box(&mut s, "f_direction");
    s.click(way, false);
    choose(&mut s, "f_type", "lt_up_to_next");
    ok(&mut s, "leaning bar");
    volume(&s, body(&s)) - roof
}

#[test]
fn a_leaning_bar_ends_on_flat_and_on_leaning_faces() {
    // Its cross-section on the sketch is 100: to a plane 20 above, 2000.
    let flat = leaning_bar(0.0);
    assert!(rel_close(flat, 2000.0, NEAR), "{flat}");
    // To the plane z = 20 + x tan 30, met along (1, 0, 1): the height of the
    // bar is (20 + x tan 30) / (1 - tan 30), x at its middle 5.
    let leaning = leaning_bar(30.0);
    let t = 30f64.to_radians().tan();
    let expected = 100.0 * (20.0 + 5.0 * t) / (1.0 - t);
    assert!(rel_close(leaning, expected, NEAR), "{leaning} {expected}");
}

#[test]
fn a_stepped_floor_keeps_a_distance() {
    let mut s = Session::new();
    // A floor 5 high for x under 10 and 8 high beyond.
    let low = sketch_rect(&mut s, 20.0, 10.0);
    pad(&mut s, low, 5.0);
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(10.0, 0.0), v2(20.0, 10.0));
    let high = exit(&mut s);
    pad(&mut s, high, 8.0);
    let floor = volume(&s, body(&s));
    assert!(rel_close(floor, 1300.0, NEAR));
    // A bar from 20 above down to 1 above the floor: 100 x 14 + 100 x 11.
    s.click_empty();
    run(&mut s, "ref_plane");
    click_named(&mut s, "xy plane");
    length(&mut s, "f_pl_offset", 20.0);
    ok(&mut s, "plane");
    let above = last(&s);
    let above = name(&s, above);
    sketch_on(&mut s, &above);
    rectangle(&mut s, v2(0.0, 0.0), v2(20.0, 10.0));
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    flag(&mut s, "f_reversed", true);
    choose(&mut s, "f_type", "lt_up_to_next");
    length(&mut s, "f_offset", -1.0);
    ok(&mut s, "bar");
    assert_volume(&s, body(&s), 1300.0 + 2500.0, NEAR);
}

#[test]
fn a_pocket_takes_what_is_outside_its_outline() {
    let mut s = Session::new();
    let sk = sketch_rect(&mut s, 100.0, 100.0);
    pad(&mut s, sk, 10.0);
    sketch_on_face(&mut s, v3(5.0, 5.0, 10.0));
    let c = at(&s, v3(50.0, 50.0, 10.0));
    circle(&mut s, c, 20.0);
    let sk = exit(&mut s);
    start_on(&mut s, "pocket", sk);
    choose(&mut s, "f_type", "lt_up_to_last");
    flag(&mut s, "f_extrude_outside", true);
    ok(&mut s, "outside");
    assert_volume(&s, body(&s), PI * 400.0 * 10.0, NEAR);
}
