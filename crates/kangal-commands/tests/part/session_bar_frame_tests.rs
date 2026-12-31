// SPDX-License-Identifier: AGPL-3.0-or-later
//! Frame of Part Design (docs/design/frame.md), driven like a user: a gate from one
//! sketch, its bodies when the sketch changes, corners, plates, a formula.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::frame::Frame;
use crate::parts::*;
use crate::session::Session;

/// A sketch with a square of `size` and one with the profile of 40 x 40.
fn skeleton(size: f64) -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    sketch_on(&mut s, "zx plane");
    rectangle(&mut s, v2(-20.0, -20.0), v2(20.0, 20.0));
    let profile = exit(&mut s);
    s.click_empty();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(size, size));
    let lines = exit(&mut s);
    s.click_empty();
    (s, lines, profile)
}

fn gate() -> (Session, FeatureId) {
    let (mut s, lines, profile) = skeleton(1000.0);
    run(&mut s, "bar_frame");
    s.click(lines, false);
    choose(&mut s, "f_frame_from", "frame_from_sketch");
    s.click(profile, false);
    ok(&mut s, "frame");
    let frame = id(&s, "Frame.1");
    (s, frame)
}

fn data(s: &Session, frame: FeatureId) -> &Frame {
    match &s.cx.doc.feature(frame).unwrap().kind {
        FeatureKind::Frame(x) => x,
        k => panic!("{k:?}"),
    }
}

/// Every body with material: id and volume.
fn bodies(s: &Session) -> Vec<(FeatureId, f64)> {
    let all = s.cx.doc.bodies().into_iter();
    let made = all.filter(|b| s.cx.build.shape(*b).is_some());
    made.map(|b| (b, volume(s, b))).collect()
}

fn check(s: &Session, expected: &[f64]) {
    let made = bodies(s);
    assert_eq!(made.len(), expected.len(), "{made:?}");
    for ((body, v), e) in made.iter().zip(expected) {
        assert_valid(s, *body);
        assert!((v - e).abs() < 1e-3, "{made:?} for {expected:?}");
    }
}

fn row_of(s: &mut Session, key: &str, row: usize) {
    let rows = s.list_rows(key).len();
    assert!(row < rows, "{key} has {rows}");
    let selected = Some(row);
    s.set_field(key, FieldValue::List { rows, selected });
}

#[test]
fn a_square_with_mitres_gives_four_bars() {
    let (mut s, frame) = gate();
    check(&s, &[1_600_000.0; 4]);
    assert_eq!(errors(&s), vec![]);
    assert_eq!(s.cx.doc.pieces_of(frame).len(), 3);
    let second = id(&s, "PartBody bar 1");
    // One undo step.
    run(&mut s, "undo");
    assert_eq!(bodies(&s).len(), 0);
    run(&mut s, "redo");
    assert_eq!(id(&s, "PartBody bar 1"), second);
    // One after the other: 1040 and 960, or 1000 where one is cut and one runs.
    s.activate(frame);
    choose(&mut s, "f_frame_two", "frame_in_turn");
    ok(&mut s, "in turn");
    let whole: f64 = bodies(&s).iter().map(|b| b.1).sum();
    assert!((whole - 6_400_000.0).abs() < 1e-3, "{whole}");
    assert_eq!(id(&s, "PartBody bar 1"), second);
    // The file keeps bodies and what makes them.
    let again = reopen(&s);
    assert_eq!(data(&again, frame), data(&s, frame));
    assert_eq!(bodies(&again), bodies(&s));
}

#[test]
fn a_piece_opens_the_frame_and_keeps_what_was_done_to_it() {
    let (mut s, frame) = gate();
    let piece = s.cx.doc.pieces_of(frame)[0];
    let body = s.cx.doc.body_of(piece).unwrap();
    s.activate(piece);
    assert_eq!(s.active_id(), Some("bar_frame"));
    length(&mut s, "f_frame_gap", 2.0);
    ok(&mut s, "gap");
    // Each end is cut 1 back from the mitre, square to the cut.
    let less = 2.0 * 1600.0 * std::f64::consts::SQRT_2;
    check(&s, &[1_600_000.0 - less; 4]);
    assert_eq!(s.cx.doc.body_of(piece), Some(body));
}

#[test]
fn a_bar_more_gets_a_body_and_one_less_gives_it_up() {
    let (mut s, lines, profile) = skeleton(1000.0);
    let edges = s.cx.doc.sketch(lines).unwrap().profile_elements().len();
    assert_eq!(edges, 4);
    run(&mut s, "bar_frame");
    choose(&mut s, "f_frame_from", "frame_from_sketch");
    s.click(profile, false);
    s.click(lines, false);
    ok(&mut s, "frame");
    let frame = id(&s, "Frame.1");
    // A post in the middle of the gate.
    s.activate(lines);
    line(&mut s, v2(500.0, 0.0), v2(500.0, 1000.0));
    exit(&mut s);
    assert_eq!(s.cx.build.error(frame), Some("warn_frame_loose"));
    assert_eq!(bodies(&s).len(), 4);
    s.activate(frame);
    ok(&mut s, "again");
    assert_eq!(errors(&s), vec![]);
    let all = bodies(&s);
    assert_eq!(all.len(), 5);
    assert!((all[4].1 - 960.0 * 1600.0).abs() < 1e-3, "{all:?}");
}

#[test]
fn a_cap_and_a_profile_of_the_library() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    line(&mut s, v2(0.0, 0.0), v2(600.0, 0.0));
    let lines = exit(&mut s);
    s.click_empty();
    run(&mut s, "bar_frame");
    s.click(lines, false);
    choose(&mut s, "f_frame_size", "80x80x4");
    s.press("f_frame_plate_add");
    length(&mut s, "f_frame_plate_thickness", 6.0);
    ok(&mut s, "post");
    let frame = id(&s, "Frame.1");
    let area = |s: &Session| data(s, frame).section.clone();
    let made = bodies(&s);
    assert_eq!(made.len(), 2);
    // The bar takes six millimetres less than its line.
    let cap = made[1].1 / 6.0;
    assert!(
        cap > 6000.0 && cap < 6400.0,
        "80 x 80 with round corners: {cap}"
    );
    let material = s.cx.doc.state.materials.of_body(made[1].0).unwrap();
    assert_eq!(material.name, "Steel");
    let before = area(&s);
    // The size is a number a formula can give.
    s.activate(frame);
    choose(&mut s, "f_frame_size", "100x100x4");
    ok(&mut s, "larger");
    assert_ne!(before, area(&s));
    assert!(bodies(&s)[1].1 > 6.0 * 9000.0);
}

#[test]
fn another_bar_goes_first_at_one_corner() {
    let (mut s, frame) = gate();
    s.activate(frame);
    choose(&mut s, "f_frame_two", "frame_in_turn");
    ok(&mut s, "in turn");
    let before = bodies(&s);
    s.activate(frame);
    row_of(&mut s, "f_frame_corners", 0);
    s.press("f_frame_corner_next");
    ok(&mut s, "turned");
    assert_eq!(data(&s, frame).corners.len(), 1);
    let after = bodies(&s);
    let changed = before
        .iter()
        .zip(&after)
        .filter(|(a, b)| (a.1 - b.1).abs() > 1.0);
    // 40 of length go from the one to the other.
    let changed: Vec<f64> = changed.map(|(a, b)| (b.1 - a.1) / 1600.0).collect();
    assert_eq!(changed.len(), 2, "{changed:?}");
    assert!((changed[0] + changed[1]).abs() < 1e-6 && (changed[0].abs() - 40.0).abs() < 1e-6);
}

#[test]
fn an_empty_dialog_says_what_is_missing() {
    let mut s = Session::new();
    run(&mut s, "bar_frame");
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(s.error, Some("err_frame_no_line"));
}
