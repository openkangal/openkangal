// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shaft and Groove up to a plane, a face and the next face, driven through
//! the session like a user (docs/design/revolve.md §8).

use crate::parts::*;
use crate::reference::{FramePart, FrameRef};
use crate::session::Session;
use std::f64::consts::PI;

/// The mean of `stop(r) * r` over the radii `a` to `b`, times their width:
/// the area swept when the radius `r` turns by `stop(r)`.
fn swept(a: f64, b: f64, stop: impl Fn(f64) -> f64) -> f64 {
    let n = 2000;
    let h = (b - a) / n as f64;
    let f = |k: usize| {
        let r = a + h * k as f64;
        r * stop(r)
    };
    let middle: f64 = (1..n)
        .map(|k| f(k) * if k % 2 == 1 { 4.0 } else { 2.0 })
        .sum();
    (f(0) + middle + f(n)) * h / 3.0
}

/// A round post of radius 3 and height 10 whose axis is 12 from the z axis,
/// on +y, and the outline of an arm on the zx plane: 10 to 14 from the z
/// axis along x, 2 to 5 high.
fn post_and_arm(s: &mut Session) -> crate::doc::FeatureId {
    sketch_on(s, "xy plane");
    circle(s, v2(0.0, 12.0), 3.0);
    let post = exit(s);
    pad(s, post, 10.0);
    sketch_on(s, "zx plane");
    let (a, b) = (at(s, v3(10.0, 0.0, 2.0)), at(s, v3(14.0, 0.0, 5.0)));
    rectangle(s, a, b);
    exit(s)
}

fn start_arm(s: &mut Session, arm: crate::doc::FeatureId) {
    start_on(s, "shaft", arm);
    activate_box(s, "f_revolve_axis");
    s.click_frame(FrameRef::origin(FramePart::Z), false);
}

fn part_volume(s: &Session) -> f64 {
    let part = id(s, "PartBody");
    assert_valid(s, part);
    volume(s, part)
}

/// Where the arm at radius `r` meets the post.
fn at_post(r: f64) -> f64 {
    ((r * r + 144.0 - 9.0) / (24.0 * r)).asin()
}

#[test]
fn a_shaft_turns_up_to_planes_and_a_post() {
    let post = PI * 9.0 * 10.0;
    let by_post = 3.0 * swept(10.0, 14.0, at_post);
    // Up to the post by its face, and as the next face.
    for next in [false, true] {
        let mut s = Session::new();
        let arm = post_and_arm(&mut s);
        start_arm(&mut s, arm);
        if next {
            choose(&mut s, "f_turn_type1", "lt_up_to_next");
        } else {
            choose(&mut s, "f_turn_type1", "tt_up_to_face");
            click_face(&mut s, v3(3.0, 12.0, 8.0), false);
        }
        assert!(!has_row(&s, "f_first_angle"));
        ok(&mut s, "an arm up to the post");
        assert_eq!(errors(&s), Vec::new());
        assert!(rel_close(part_volume(&s), post + by_post, 1e-6));
        let back = reopen(&s);
        assert!(rel_close(part_volume(&back), post + by_post, 1e-6));
    }
    // To the plane through the axis on the other side of the post, and 30
    // degrees to the back.
    let mut s = Session::new();
    let arm = post_and_arm(&mut s);
    start_arm(&mut s, arm);
    choose(&mut s, "f_turn_type1", "tt_up_to_face");
    click_named(&mut s, "yz plane");
    angle(&mut s, "f_second_angle", 30.0);
    ok(&mut s, "an arm into the post");
    let ring = 3.0 * (14.0 * 14.0 - 100.0) / 2.0;
    let in_post = 3.0 * (PI / 2.0 * 48.0 - swept(10.0, 14.0, at_post));
    let want = post + ring * (PI / 2.0 + PI / 6.0) - in_post;
    println!("{} for {want}", part_volume(&s));
    assert!(rel_close(part_volume(&s), want, 1e-6));
}

#[test]
fn a_groove_turns_out_of_the_material() {
    // A block from x = -20 to 20, y = 5 to 30, and a channel about z that
    // begins inside it on the yz plane.
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(-20.0, 5.0), v2(20.0, 30.0));
    let block = exit(&mut s);
    pad(&mut s, block, 10.0);
    sketch_on(&mut s, "yz plane");
    let (a, b) = (at(&s, v3(0.0, 10.0, 7.0)), at(&s, v3(0.0, 14.0, 10.0)));
    rectangle(&mut s, a, b);
    let channel = exit(&mut s);
    start_on(&mut s, "groove", channel);
    activate_box(&mut s, "f_revolve_axis");
    s.click_frame(FrameRef::origin(FramePart::Z), false);
    choose(&mut s, "f_turn_type1", "lt_up_to_next");
    choose(&mut s, "f_turn_type2", "lt_up_to_next");
    ok(&mut s, "a channel out of both sides");
    // From the y axis each radius leaves the block at y = 5.
    let side = 3.0 * swept(10.0, 14.0, |r| (5.0 / r).acos());
    let want = 40.0 * 25.0 * 10.0 - 2.0 * side;
    assert!(rel_close(part_volume(&s), want, 1e-6));
}

#[test]
fn a_limit_that_cannot_stop_the_profile_says_so() {
    let mut s = Session::new();
    let arm = post_and_arm(&mut s);
    start_arm(&mut s, arm);
    choose(&mut s, "f_turn_type1", "tt_up_to_face");
    s.ok();
    assert_eq!(s.error, Some("err_turn_limit_missing"));
    // The plane the profile lies on.
    click_named(&mut s, "zx plane");
    s.ok();
    assert_eq!(s.error, Some("err_turn_starts_on"));
    // The floor is never met.
    activate_box(&mut s, "f_turn_limit1");
    click_named(&mut s, "xy plane");
    s.ok();
    assert_eq!(s.error, Some("err_turn_not_met"));
    s.cancel();
}
