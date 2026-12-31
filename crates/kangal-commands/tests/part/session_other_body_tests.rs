// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces and edges of another body as the axis, direction, plane or limit
//! of a feature (features.md §12): a sleeve of Body.2 turned about a column
//! of PartBody, and everything else that asks for such an element.

use crate::parts::*;
use crate::session::Session;
use std::f64::consts::PI;

fn in_work(s: &mut Session, body: &str) {
    s.click_empty();
    click_named(s, body);
    run(s, "define_in_work_object");
}

fn check(s: &Session, body: &str, expected: f64) {
    assert_eq!(errors(s), []);
    let b = id(s, body);
    assert_valid(s, b);
    let got = volume(s, b);
    assert!(
        rel_close(got, expected, 1e-6),
        "{body}: {got} vs {expected}"
    );
}

/// PartBody: a column of radius 5 about the line x = 30, y = 0, 20 high.
/// Body.2, empty, in work.
fn column() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(30.0, 0.0), 5.0);
    let sk = exit(&mut s);
    pad(&mut s, sk, 20.0);
    run(&mut s, "insert_body");
    s
}

/// Turns the rectangle `z`, `x` (on the zx plane) about the column.
fn turned(s: &mut Session, command: &str, z: [f64; 2], x: [f64; 2]) {
    sketch_on(s, "zx plane");
    rectangle(s, v2(z[0], x[0]), v2(z[1], x[1]));
    let sk = exit(s);
    start_on(s, command, sk);
    activate_box(s, "f_revolve_axis");
    click_face(s, v3(30.0, -5.0, 1.0), false);
    ok(s, command);
}

#[test]
fn a_shaft_and_a_groove_turn_about_a_face_of_another_body() {
    let mut s = column();
    turned(&mut s, "shaft", [2.0, 12.0], [40.0, 45.0]);
    check(&s, "Body.2", 1250.0 * PI);
    turned(&mut s, "groove", [5.0, 8.0], [44.0, 46.0]);
    check(&s, "Body.2", (1250.0 - 87.0) * PI);
    check(&reopen(&s), "Body.2", (1250.0 - 87.0) * PI);
    // Edited: the axis is still in its box.
    let made = last(&s);
    s.activate(made);
    assert!(slot(&s, "f_revolve_axis").is_some());
    ok(&mut s, "groove again");
    check(&s, "Body.2", (1250.0 - 87.0) * PI);
    // The column moves by 1 along x: what turns about it follows.
    in_work(&mut s, "PartBody");
    run(&mut s, "part_translation");
    choose(&mut s, "f_tr_mode", "tr_mode_coordinates");
    length(&mut s, "f_tr_x", 1.0);
    ok(&mut s, "translation");
    check(&s, "PartBody", 500.0 * PI);
    check(&s, "Body.2", (1150.0 - 81.0) * PI);
    s.run("undo");
    check(&s, "Body.2", (1250.0 - 87.0) * PI);
}

#[test]
fn patterns_and_a_mirror_take_another_body() {
    let mut s = column();
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(40.0, 0.0), 2.0);
    let sk = exit(&mut s);
    let peg = pad(&mut s, sk, 10.0);
    s.click_empty();
    s.click(peg, false);
    run(&mut s, "circ_pattern");
    choose(&mut s, "f_cp_mode", "cp_mode_unequal");
    integer(&mut s, "f_cp_instances", 4);
    angle(&mut s, "f_cp_angle", 90.0);
    activate_box(&mut s, "f_cp_axis");
    click_face(&mut s, v3(30.0, -5.0, 1.0), false);
    ok(&mut s, "circular pattern");
    check(&s, "Body.2", 160.0 * PI);
    let body = id(&s, "Body.2");
    assert_box(&s, body, v3(18.0, -12.0, 0.0), v3(42.0, 12.0, 10.0), 1e-6);
    // The column's top face: a mirror plane at z = 20.
    s.click_empty();
    run(&mut s, "part_mirror");
    click_face(&mut s, v3(30.0, 0.0, 20.0), false);
    ok(&mut s, "mirror");
    check(&s, "Body.2", 320.0 * PI);
    assert_box(&s, body, v3(18.0, -12.0, 0.0), v3(42.0, 12.0, 40.0), 1e-6);
    check(&reopen(&s), "Body.2", 320.0 * PI);
}

#[test]
fn a_rectangular_pattern_runs_along_another_body() {
    let mut s = column();
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(50.0, 0.0), 2.0);
    let sk = exit(&mut s);
    let peg = pad(&mut s, sk, 10.0);
    s.click_empty();
    s.click(peg, false);
    run(&mut s, "rect_pattern");
    choose(&mut s, "f_pat_mode1", "pat_mode_instances_spacing");
    integer(&mut s, "f_pat_instances1", 3);
    length(&mut s, "f_pat_spacing1", 15.0);
    activate_box(&mut s, "f_pat_reference1");
    click_face(&mut s, v3(30.0, 0.0, 20.0), false);
    ok(&mut s, "rectangular pattern");
    check(&s, "Body.2", 120.0 * PI);
}

/// The first body turns a ring about a copy that a pattern of the second
/// makes: the pattern is updated before the ring, which follows it.
#[test]
fn a_shaft_of_the_first_body_turns_about_a_patterned_copy_of_a_later_one() {
    let mut s = column();
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(50.0, 0.0), 2.0);
    let sk = exit(&mut s);
    let peg = pad(&mut s, sk, 10.0);
    s.click_empty();
    s.click(peg, false);
    run(&mut s, "rect_pattern");
    activate_box(&mut s, "f_pat_reference1");
    click_named(&mut s, "yz plane");
    integer(&mut s, "f_pat_instances1", 2);
    length(&mut s, "f_pat_spacing1", 15.0);
    ok(&mut s, "rectangular pattern");
    let pattern = last(&s);
    in_work(&mut s, "PartBody");
    sketch_on(&mut s, "zx plane");
    rectangle(&mut s, v2(2.0, 70.0), v2(12.0, 73.0));
    let sk = exit(&mut s);
    start_on(&mut s, "shaft", sk);
    activate_box(&mut s, "f_revolve_axis");
    click_face(&mut s, v3(65.0, -2.0, 1.0), false);
    ok(&mut s, "shaft");
    check(&s, "PartBody", (500.0 + 390.0) * PI);
    check(&reopen(&s), "PartBody", (500.0 + 390.0) * PI);
    s.click_empty();
    s.activate(pattern);
    length(&mut s, "f_pat_spacing1", 14.0);
    ok(&mut s, "pattern again");
    check(&s, "PartBody", (500.0 + 450.0) * PI);
}

/// PartBody: a wedge 10 thick with the slope from (30, z 0) to (0, z 40).
fn wedge(s: &mut Session) {
    sketch_on(s, "zx plane");
    polygon(s, &[v2(0.0, 0.0), v2(40.0, 0.0), v2(0.0, 30.0)]);
    let sk = exit(s);
    pad(s, sk, 10.0);
}

/// A point of the slope and one of its edges on the sketch plane.
const SLOPE: (f64, f64) = (15.0, 20.0);

#[test]
fn a_pad_runs_along_an_edge_and_up_to_a_face_of_another_body() {
    let mut s = Session::new();
    wedge(&mut s);
    run(&mut s, "insert_body");
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(100.0, 0.0), 2.0);
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    length(&mut s, "f_length", 10.0);
    activate_box(&mut s, "f_direction");
    click_edge(&mut s, v3(SLOPE.0, 0.0, SLOPE.1), false);
    ok(&mut s, "pad along the slope");
    // 10 along (-0.6, 0, 0.8).
    check(&s, "Body.2", 32.0 * PI);
    let body = id(&s, "Body.2");
    assert_box(&s, body, v3(92.0, -2.0, 0.0), v3(102.0, 2.0, 8.0), 1e-6);
    // A post up to the plane of the slope, which is at z = 80/3 over it.
    run(&mut s, "insert_body");
    let (_, face) = face_at(&s, v3(SLOPE.0, 5.0, SLOPE.1));
    let wedge = id(&s, "PartBody");
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(10.0, 50.0), 2.0);
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    choose(&mut s, "f_type", "lt_up_to_plane");
    activate_box(&mut s, "f_limit");
    s.click_sub(wedge, face, false);
    ok(&mut s, "pad up to the slope");
    check(&s, "Body.3", 4.0 * PI * 80.0 / 3.0);
    check(&reopen(&s), "Body.3", 4.0 * PI * 80.0 / 3.0);
}

#[test]
fn a_pad_stops_on_a_curved_face_of_another_body() {
    let mut s = column();
    sketch_on(&mut s, "yz plane");
    circle(&mut s, v2(0.0, 10.0), 1.0);
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    choose(&mut s, "f_type", "lt_up_to_surface");
    activate_box(&mut s, "f_limit");
    click_face(&mut s, v3(30.0, -5.0, 1.0), false);
    ok(&mut s, "pad up to the column");
    assert_eq!(errors(&s), []);
    let body = id(&s, "Body.2");
    assert_valid(&s, body);
    // The mean of 30 - sqrt(25 - y²) over the disc of radius 1.
    let mean = 30.0 - (5.0 - 0.25 / 10.0 - 0.125 / 1000.0);
    assert_volume(&s, body, PI * mean, 1e-5);
}

#[test]
fn a_pad_meets_a_round_column_from_any_side() {
    // Wherever the seam of the column's face is.
    for (plane, at, column) in [
        ("yz plane", v2(0.0, 10.0), v2(30.0, 0.0)),
        ("yz plane", v2(0.0, 10.0), v2(-30.0, 0.0)),
        ("zx plane", v2(10.0, 0.0), v2(0.0, 30.0)),
        ("zx plane", v2(10.0, 0.0), v2(0.0, -30.0)),
    ] {
        let mut s = Session::new();
        sketch_on(&mut s, "xy plane");
        circle(&mut s, column, 5.0);
        let sk = exit(&mut s);
        pad(&mut s, sk, 20.0);
        sketch_on(&mut s, plane);
        circle(&mut s, at, 1.0);
        let sk = exit(&mut s);
        start_on(&mut s, "pad", sk);
        if column.x + column.y < 0.0 {
            flag(&mut s, "f_reversed", true);
        }
        choose(&mut s, "f_type", "lt_up_to_surface");
        activate_box(&mut s, "f_limit");
        click_face(&mut s, v3(column.x + 3.0, column.y + 4.0, 1.0), false);
        ok(&mut s, "pad up to the column");
        assert_eq!(errors(&s), []);
        let body = id(&s, "PartBody");
        assert_valid(&s, body);
        let mean = 30.0 - (5.0 - 0.25 / 10.0 - 0.125 / 1000.0);
        assert_volume(&s, body, PI * (500.0 + mean), 1e-5);
    }
}

#[test]
fn a_draft_opens_from_a_plane_of_another_body() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(10.0, 10.0));
    let sk = exit(&mut s);
    pad(&mut s, sk, 5.0);
    run(&mut s, "insert_body");
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(50.0, 0.0), v2(70.0, 20.0));
    let sk = exit(&mut s);
    pad(&mut s, sk, 10.0);
    s.click_empty();
    run(&mut s, "draft_angle");
    angle(&mut s, "f_draft_angle_angle", 10.0);
    activate_box(&mut s, "f_draft_angle_neutral");
    click_face(&mut s, v3(5.0, 5.0, 5.0), false);
    assert_eq!(s.error, None);
    click_face(&mut s, v3(70.0, 10.0, 5.0), false);
    ok(&mut s, "draft");
    // Neutral at half height: as much on as off.
    check(&s, "Body.2", 4000.0);
    let (_, hi) = bbox(solid(&s, id(&s, "Body.2")));
    let out = 70.0 + 5.0 * 10f64.to_radians().tan();
    assert!((hi.x - out).abs() < 1e-6, "{} vs {out}", hi.x);
}

#[test]
fn an_earlier_body_may_use_a_later_one_but_not_in_a_circle() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(100.0, 0.0), 2.0);
    let sk = exit(&mut s);
    let post = pad(&mut s, sk, 10.0);
    run(&mut s, "insert_body");
    wedge(&mut s);
    let slope = last(&s);
    // Redefined with an edge of the body drawn after it.
    s.activate(post);
    activate_box(&mut s, "f_direction");
    click_edge(&mut s, v3(SLOPE.0, 0.0, SLOPE.1), false);
    ok(&mut s, "post along the slope");
    check(&s, "PartBody", 32.0 * PI);
    check(&s, "Body.2", 6000.0);
    check(&reopen(&s), "PartBody", 32.0 * PI);
    // The wedge cannot in turn follow the post: the message says so.
    s.activate(slope);
    activate_box(&mut s, "f_direction");
    click_face(&mut s, v3(92.0 + 2.0, 0.0, 8.0), false);
    s.ok();
    assert_eq!(s.error, Some("err_ref_later"));
    s.cancel();
    check(&s, "Body.2", 6000.0);
}
