// SPDX-License-Identifier: AGPL-3.0-or-later
//! Move Face, driven through the session like a user: a plate with bores
//! whose end, bores and rounds are changed without their features.

use crate::command::FieldValue;
use crate::doc::FeatureKind;
use crate::parts::*;
use crate::session::Session;
use std::f64::consts::PI;

/// A plate 100 x 60 x 20 with two bores of radius 5 at x = 25 and 75.
fn plate() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(100.0, 60.0));
    circle(&mut s, v2(25.0, 30.0), 5.0);
    circle(&mut s, v2(75.0, 30.0), 5.0);
    let sk = exit(&mut s);
    pad(&mut s, sk, 20.0);
    s.click_empty();
    s
}

fn part_volume(s: &Session) -> f64 {
    let body = id(s, "PartBody");
    assert_valid(s, body);
    volume(s, body)
}

fn near(got: f64, expected: f64) {
    assert!(rel_close(got, expected, 1e-9), "{got} vs {expected}");
}

const PLATE: f64 = 120000.0 - 1000.0 * PI;

#[test]
fn an_end_moves_and_the_bore_beside_it_takes_another_size() {
    let mut s = plate();
    near(part_volume(&s), PLATE);
    run(&mut s, "move_face");
    s.ok();
    assert_eq!(s.error, Some("err_move_face_no_faces"));
    click_face(&mut s, v3(100.0, 30.0, 10.0), false);
    assert_eq!(s.grips().len(), 1);
    length(&mut s, "f_move_face_distance", 5.0);
    ok(&mut s, "the end");
    near(part_volume(&s), PLATE + 6000.0);
    // Both bores, by the button.
    s.click_empty();
    run(&mut s, "move_face");
    click_face(&mut s, v3(30.0, 30.0, 10.0), false);
    choose(&mut s, "f_move_face_way", "mf_size");
    assert_eq!(row(&s, "f_move_face_radius"), FieldValue::Length(5.0));
    s.press("f_move_face_alike");
    assert!(!has_row(&s, "f_move_face_alike"));
    length(&mut s, "f_move_face_radius", 6.0);
    ok(&mut s, "the bores");
    let wanted = 126000.0 - 2.0 * 36.0 * 20.0 * PI;
    near(part_volume(&s), wanted);
    near(part_volume(&reopen(&s)), wanted);
    // Undone and changed again.
    s.activate(last(&s));
    assert_eq!(s.active_id(), Some("move_face"));
    length(&mut s, "f_move_face_radius", 4.0);
    ok(&mut s, "smaller bores");
    near(part_volume(&s), 126000.0 - 2.0 * 16.0 * 20.0 * PI);
}

#[test]
fn an_end_turns_about_its_edge() {
    let mut s = plate();
    run(&mut s, "move_face");
    click_face(&mut s, v3(100.0, 30.0, 10.0), false);
    choose(&mut s, "f_move_face_way", "mf_turn");
    // About its middle as much goes in as out.
    angle(&mut s, "f_move_face_angle", 5.0);
    assert!(s.preview.is_some());
    activate_box(&mut s, "f_move_face_axis");
    click_edge(&mut s, v3(100.0, 30.0, 0.0), false);
    ok(&mut s, "turned");
    let more = 0.5 * 20.0 * 20.0 * 5f64.to_radians().tan() * 60.0;
    near((part_volume(&s) - PLATE).abs(), more);
}

#[test]
fn it_says_how_far_it_goes() {
    let mut s = plate();
    run(&mut s, "move_face");
    // The bore at x = 75 runs out of the plate at 20.
    click_face(&mut s, v3(80.0, 30.0, 10.0), false);
    s.ok();
    assert_eq!(s.error, Some("err_move_face_needs_direction"));
    activate_box(&mut s, "f_move_face_direction");
    click_face(&mut s, v3(100.0, 30.0, 10.0), false);
    length(&mut s, "f_move_face_distance", 10.0);
    assert!(s.preview.is_some());
    length(&mut s, "f_move_face_distance", 40.0);
    s.ok();
    assert_eq!(s.error, Some("err_move_face_reach"));
    assert!(note(&s, "f_move_face_state").unwrap().contains("20"));
    length(&mut s, "f_move_face_distance", 10.0);
    ok(&mut s, "moved bore");
    near(part_volume(&s), PLATE);
    let moved = s.cx.doc.feature(last(&s)).unwrap();
    assert!(matches!(moved.kind, FeatureKind::MoveFace(_)));
}
