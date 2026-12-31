// SPDX-License-Identifier: AGPL-3.0-or-later
//! The options of Pad, Pocket and Shaft (docs/design/part-options.md §1 and
//! §2): thick profiles, drafted sides, some outlines of a sketch, a face as
//! the profile; each through the dialog, edited again, saved and undone.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::options::{table, RowValue};
use crate::parts::*;
use crate::session::Session;
use std::f64::consts::PI;

const BODY: &str = "PartBody";

fn part_volume(s: &Session) -> f64 {
    let body = id(s, BODY);
    assert_valid(s, body);
    volume(s, body)
}

fn near(got: f64, expected: f64) {
    assert!(rel_close(got, expected, 1e-6), "{got} vs {expected}");
}

/// A frame of 60 x 40 mm outside, 50 x 30 inside, 30 high.
fn frame(s: &mut Session) -> FeatureId {
    sketch_on(s, "xy plane");
    rectangle(s, v2(0.0, 0.0), v2(60.0, 40.0));
    rectangle(s, v2(5.0, 5.0), v2(55.0, 35.0));
    let sk = exit(s);
    pad(s, sk, 30.0)
}

#[test]
fn an_open_profile_makes_a_wall_and_its_values_come_back() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    lines(&mut s, &[v2(0.0, 0.0), v2(60.0, 0.0), v2(60.0, 40.0)]);
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    assert!(!has_row(&s, "f_extrude_thickness1"));
    flag(&mut s, "f_extrude_thick", true);
    flag(&mut s, "f_extrude_neutral", true);
    length(&mut s, "f_extrude_thickness1", 4.0);
    length(&mut s, "f_length", 25.0);
    ok(&mut s, "thick pad");
    let wall = last(&s);
    // Symmetric about the L: its mitred corner evens out.
    near(part_volume(&s), 100.0 * 4.0 * 25.0);

    s.activate(wall);
    assert_eq!(
        row(&s, "f_extrude_thickness1"),
        crate::command::FieldValue::Length(4.0)
    );
    flag(&mut s, "f_extrude_neutral", false);
    length(&mut s, "f_extrude_thickness1", 0.0);
    length(&mut s, "f_extrude_thickness2", 3.0);
    ok(&mut s, "edited wall");
    // One side of the L: 9 mm2 more or less at the corner.
    let one_side = part_volume(&s) / 25.0;
    assert!(
        rel_close(one_side, 309.0, 1e-6) || rel_close(one_side, 291.0, 1e-6),
        "{one_side}"
    );
    let again = reopen(&s);
    near(part_volume(&again), one_side * 25.0);
    s.run("undo");
    near(part_volume(&s), 100.0 * 4.0 * 25.0);
}

#[test]
fn merge_ends_runs_a_web_to_the_walls_of_a_frame() {
    let mut s = Session::new();
    frame(&mut s);
    let before = part_volume(&s);
    sketch_on(&mut s, "xy plane");
    line(&mut s, v2(15.0, 20.0), v2(45.0, 20.0));
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    flag(&mut s, "f_extrude_thick", true);
    flag(&mut s, "f_extrude_neutral", true);
    length(&mut s, "f_extrude_thickness1", 4.0);
    flag(&mut s, "f_extrude_merge_ends", true);
    length(&mut s, "f_length", 20.0);
    ok(&mut s, "web");
    near(part_volume(&s) - before, 50.0 * 4.0 * 20.0);
}

#[test]
fn drafted_sides_narrow_away_from_the_sketch() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(40.0, 30.0));
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    assert!(!s.more_open(), "the draft is kept under More");
    angle(&mut s, "f_extrude_draft", 5.0);
    length(&mut s, "f_length", 20.0);
    ok(&mut s, "drafted pad");
    let t = 5f64.to_radians().tan();
    let expected =
        |h: f64| 1200.0 * h - 2.0 * 70.0 * t * h * h / 2.0 + 4.0 * t * t * h.powi(3) / 3.0;
    near(part_volume(&s), expected(20.0));
    // More opens by itself on a pad that uses it.
    let pad = last(&s);
    s.activate(pad);
    assert!(s.more_open());
    length(&mut s, "f_length", 12.0);
    ok(&mut s, "edited");
    near(part_volume(&s), expected(12.0));
}

#[test]
fn some_outlines_of_one_sketch_make_a_pad_and_a_pocket() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    let plate = rectangle(&mut s, v2(0.0, 0.0), v2(60.0, 40.0));
    let bore = circle(&mut s, v2(20.0, 20.0), 6.0);
    circle(&mut s, v2(45.0, 20.0), 4.0);
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    activate_box(&mut s, "f_profile_outlines");
    s.click_sketch_element(sk, plate[1], false);
    length(&mut s, "f_length", 10.0);
    ok(&mut s, "plate");
    near(part_volume(&s), 24000.0);
    // The same sketch again: one bore of the two.
    start_on(&mut s, "pocket", sk);
    activate_box(&mut s, "f_profile_outlines");
    s.click_sketch_element(sk, bore, false);
    flag(&mut s, "f_reversed", true);
    choose(&mut s, "f_type", "lt_up_to_last");
    if try_ok(&mut s).is_err() {
        // The default side already runs into the plate.
        flag(&mut s, "f_reversed", false);
        ok(&mut s, "bore");
    }
    near(part_volume(&s), 24000.0 - PI * 36.0 * 10.0);
    near(part_volume(&reopen(&s)), 24000.0 - PI * 36.0 * 10.0);
}

#[test]
fn a_face_is_a_profile_and_follows_the_part() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(40.0, 30.0));
    circle(&mut s, v2(20.0, 15.0), 5.0);
    let sk = exit(&mut s);
    let base = pad(&mut s, sk, 10.0);
    let area = 1200.0 - PI * 25.0;
    s.click_empty();
    run(&mut s, "pad");
    click_face(&mut s, v3(3.0, 3.0, 10.0), false);
    length(&mut s, "f_length", 5.0);
    ok(&mut s, "pad on a face");
    let second = last(&s);
    near(part_volume(&s), area * 15.0);
    let FeatureKind::Pad(ext) = &s.cx.doc.feature(second).unwrap().kind else {
        panic!("a pad")
    };
    assert_eq!(ext.sketch, base, "it belongs to the pad with the face");
    assert!(!s.cx.doc.feature(base).unwrap().hidden);
    // The base grows: the second pad stays on its top.
    s.activate(base);
    length(&mut s, "f_length", 22.0);
    ok(&mut s, "higher base");
    near(part_volume(&s), area * 27.0);
}

#[test]
fn a_face_clicked_by_the_way_does_not_replace_the_sketch() {
    let mut s = Session::new();
    frame(&mut s);
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(100.0, 0.0), 5.0);
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    click_face(&mut s, v3(2.0, 20.0, 30.0), false);
    assert_eq!(
        slot(&s, "f_profile"),
        Some(crate::command::Pick::Feature(sk))
    );
}

#[test]
fn a_face_turns_about_an_edge() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(20.0, 10.0));
    let sk = exit(&mut s);
    pad(&mut s, sk, 10.0);
    s.click_empty();
    run(&mut s, "shaft");
    click_face(&mut s, v3(20.0, 5.0, 5.0), false);
    // No axis of its own: the Axis box waits.
    click_edge(&mut s, v3(20.0, 0.0, 5.0), false);
    ok(&mut s, "shaft from a face");
    // A full turn about the block's vertical edge; a quarter of it lies in
    // the block.
    near(part_volume(&s), 2000.0 + 0.75 * PI * 100.0 * 10.0);
}

/// The section is closed at first, stays as the user left it for each
/// command, and hands a waiting box on when it is folded away.
#[test]
fn more_stays_as_the_user_left_it() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(40.0, 30.0));
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    assert!(!s.more_open());
    s.set_more_open(true);
    s.cancel();
    start_on(&mut s, "pad", sk);
    assert!(s.more_open(), "as it was left");
    activate_box(&mut s, "f_profile_outlines");
    s.set_more_open(false);
    let FieldValue::Slot { active, .. } = row(&s, "f_profile_outlines") else {
        panic!("a box");
    };
    assert!(!active, "no pick goes into a hidden box");
    s.cancel();
    // Another command has its own; the option says how all begin.
    start_on(&mut s, "pocket", sk);
    assert!(!s.more_open());
    s.cancel();
    let mut o = s.options().clone();
    o.set(&table::MORE_OPEN, &RowValue::Flag(true)).unwrap();
    s.change_options(o);
    start_on(&mut s, "pocket", sk);
    assert!(s.more_open());
    s.cancel();
    start_on(&mut s, "pad", sk);
    assert!(!s.more_open(), "left closed");
}

/// Outlines drawn over each other are one block, holes that touch or cross are
/// all cut (docs/design/profiles.md); every face has a name of its own and
/// the next feature finds the faces of the one before.
#[test]
fn outlines_that_cross_or_touch_are_taken_together() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(40.0, 30.0));
    rectangle(&mut s, v2(20.0, 10.0), v2(60.0, 40.0));
    let sk = exit(&mut s);
    let block = pad(&mut s, sk, 5.0);
    near(part_volume(&s), 10000.0);
    let names = s.cx.build.shape(block).unwrap().faces.clone();
    assert_eq!(names.len(), 10);
    for (i, name) in names.iter().enumerate() {
        assert!(!names[..i].contains(name), "{name:?} twice");
    }
    // Two blocks side by side are one, and take a boss over the old border.
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(100.0, 0.0), v2(120.0, 20.0));
    rectangle(&mut s, v2(120.0, 0.0), v2(140.0, 20.0));
    let sk = exit(&mut s);
    pad(&mut s, sk, 5.0);
    near(part_volume(&s), 14000.0);
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(120.0, 10.0), 4.0);
    let sk = exit(&mut s);
    pad(&mut s, sk, 9.0);
    near(part_volume(&s), 14000.0 + 16.0 * PI * 4.0);
    let again = reopen(&s);
    near(part_volume(&again), 14000.0 + 16.0 * PI * 4.0);
}
