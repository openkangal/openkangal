// SPDX-License-Identifier: AGPL-3.0-or-later
//! Union Trim, driven through the session like a user
//! (docs/design/union-trim.md): what is left has the volume the pieces give.

use crate::doc::{FeatureId, FeatureKind, UnionTrim};
use crate::parts::*;
use crate::session::Session;
use glam::DVec3;
use std::f64::consts::PI;

/// Pads `sketch` from `z0` to `z1` along its plane's normal.
fn pad_between(s: &mut Session, sketch: FeatureId, z0: f64, z1: f64) -> FeatureId {
    start_on(s, "pad", sketch);
    length(s, "f_length", z1);
    length(s, "f_length2", -z0);
    ok(s, "pad");
    last(s)
}

/// A round bar of radius 5 along the normal of `plane`.
fn bar(s: &mut Session, plane: &str, z0: f64, z1: f64) -> FeatureId {
    sketch_on(s, plane);
    circle(s, v2(0.0, 0.0), 5.0);
    let sketch = exit(s);
    pad_between(s, sketch, z0, z1)
}

const PLATE: f64 = 16000.0;

/// A 40 x 40 x 10 plate in PartBody and a round pin of radius 5 through it
/// in Body.2, 20 below the plate and 30 above it.
fn pinned_plate() -> (Session, FeatureId) {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(-20.0, -20.0), v2(20.0, 20.0));
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 10.0);
    run(&mut s, "insert_body");
    bar(&mut s, "xy plane", -20.0, 40.0);
    let body = id(&s, "Body.2");
    (s, body)
}

/// The dialog, with `body` clicked for the first box.
fn open(s: &mut Session, body: FeatureId) {
    s.click_empty();
    run(s, "union_trim");
    s.click(body, false);
}

fn assert_part(s: &Session, expected: f64) {
    let part = id(s, "PartBody");
    assert_valid(s, part);
    assert_volume(s, part, expected, 1e-6);
}

fn data(s: &Session, feature: FeatureId) -> UnionTrim {
    match &s.cx.doc.feature(feature).unwrap().kind {
        FeatureKind::UnionTrim(data) => data.clone(),
        other => panic!("not a union trim: {other:?}"),
    }
}

const PIN_BOTTOM: DVec3 = DVec3::new(0.0, 0.0, -20.0);
const PIN_TOP: DVec3 = DVec3::new(0.0, 0.0, 40.0);
const PIN_SIDE: DVec3 = DVec3::new(5.0, 0.0, 30.0);

#[test]
fn a_bar_through_a_plate_loses_its_lower_end() {
    let (mut s, body) = pinned_plate();
    open(&mut s, body);
    s.ok();
    assert_eq!(s.error, Some("err_union_trim_no_faces"));
    click_face(&mut s, PIN_BOTTOM, false);
    ok(&mut s, "union trim");
    let made = last(&s);
    assert_eq!(name(&s, made), "UnionTrim.1");
    assert_eq!(s.cx.doc.operated_by(body), Some(made));
    assert_part(&s, PLATE + PI * 25.0 * 30.0);
    // Redefined: the upper end goes too.
    s.activate(made);
    click_face(&mut s, PIN_TOP, false);
    ok(&mut s, "redefined");
    assert_eq!(data(&s, made).remove.len(), 2);
    assert_part(&s, PLATE);
}

#[test]
fn a_face_to_keep_takes_the_other_pieces_away() {
    let (mut s, body) = pinned_plate();
    open(&mut s, body);
    activate_box(&mut s, "f_union_trim_keep");
    click_face(&mut s, PIN_BOTTOM, false);
    ok(&mut s, "union trim");
    let expected = PLATE + PI * 25.0 * 20.0;
    assert_part(&s, expected);
    assert_part(&reopen(&s), expected);
    // One undo step gives the two bodies back.
    run(&mut s, "undo");
    assert_eq!(s.cx.doc.operated_by(body), None);
    assert_part(&s, PLATE);
    assert_volume(&s, body, PI * 25.0 * 60.0, 1e-6);
}

#[test]
fn both_ends_of_the_bar_go_with_its_side() {
    let (mut s, body) = pinned_plate();
    open(&mut s, body);
    click_face(&mut s, PIN_SIDE, false);
    ok(&mut s, "union trim");
    assert_part(&s, PLATE);
}

#[test]
fn the_plate_goes_and_the_pin_stays() {
    let (mut s, body) = pinned_plate();
    open(&mut s, body);
    click_face(&mut s, v3(20.0, 0.0, 5.0), false);
    ok(&mut s, "union trim");
    assert_part(&s, PI * 25.0 * 60.0);
}

/// Two round bars of radius 5 crossing at right angles, one end of each
/// taken away: a corner. The bars have 16 r^3 / 3 in common.
#[test]
fn two_crossing_bars_make_an_elbow() {
    let mut s = Session::new();
    bar(&mut s, "xy plane", -30.0, 30.0);
    run(&mut s, "insert_body");
    bar(&mut s, "yz plane", -30.0, 30.0);
    let body = id(&s, "Body.2");
    open(&mut s, body);
    click_face(&mut s, v3(0.0, 0.0, -30.0), false);
    click_face(&mut s, v3(-30.0, 0.0, 0.0), false);
    ok(&mut s, "union trim");
    // Half of each bar without the middle, twice, and the middle.
    assert_part(&s, PI * 25.0 * 60.0);
}

#[test]
fn what_cannot_be_trimmed_is_said_in_words() {
    let (mut s, body) = pinned_plate();
    open(&mut s, body);
    click_face(&mut s, PIN_SIDE, false);
    activate_box(&mut s, "f_union_trim_keep");
    click_face(&mut s, PIN_TOP, false);
    s.ok();
    assert_eq!(s.error, Some("err_union_trim_both"));
    assert!(s.dialog().is_some(), "the dialog keeps the values");
    s.cancel();
    // PartBody cannot be the operated body.
    let part = id(&s, "PartBody");
    open(&mut s, part);
    s.ok();
    assert_eq!(s.error, Some("err_bool_main"));
}

/// Two square bars of 100 x 10 x 10 crossing in their middle: without the
/// cube they share four arms of 4500 are left.
#[test]
fn crossing_bars_lose_what_they_share() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(-50.0, -5.0), v2(50.0, 5.0));
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 10.0);
    run(&mut s, "insert_body");
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(-5.0, -50.0), v2(5.0, 50.0));
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 10.0);
    let body = id(&s, "Body.2");
    open(&mut s, body);
    flag(&mut s, "f_union_trim_middle", true);
    // Four arms that touch only along the edges of the cube make no solid.
    s.ok();
    assert_eq!(s.error, Some("err_union_trim_touching"));
    // Without the arms of the second bar two pieces stand apart.
    click_face(&mut s, v3(0.0, 50.0, 5.0), false);
    click_face(&mut s, v3(0.0, -50.0, 5.0), false);
    ok(&mut s, "union trim");
    assert_part(&s, 9000.0);
    assert_part(&reopen(&s), 9000.0);
}
