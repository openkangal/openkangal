// SPDX-License-Identifier: AGPL-3.0-or-later
//! Explode Pattern and the axis system by numbers its copies stand on,
//! driven through the session like a user (docs/design/features.md §13,
//! §18).

use crate::parts::*;
use crate::reference::{FramePart, FrameRef};
use crate::session::Session;
use std::f64::consts::PI;

const PLATE: f64 = 100.0 * 60.0 * 10.0;

/// A 100 x 60 x 10 plate about the origin.
fn plate() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(-50.0, -30.0), v2(50.0, 30.0));
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 10.0);
    s
}

fn part_volume(s: &Session) -> f64 {
    let part = id(s, "PartBody");
    assert_valid(s, part);
    volume(s, part)
}

fn explode(s: &mut Session, name: &str) {
    s.click_empty();
    click_named(s, name);
    run(s, "explode_pattern");
}

#[test]
fn a_row_of_holes_becomes_holes_of_their_own() {
    let mut s = plate();
    hole(&mut s, v3(-30.0, 10.0, 10.0), |s| {
        length(s, "f_hole_diameter", 8.0);
        choose(s, "f_hole_extension", "lt_up_to_last");
    });
    run(&mut s, "rect_pattern");
    s.click_frame(FrameRef::origin(FramePart::X), false);
    choose(&mut s, "f_pat_mode1", "pat_mode_instances_spacing");
    integer(&mut s, "f_pat_instances1", 3);
    length(&mut s, "f_pat_spacing1", 25.0);
    ok(&mut s, "pattern of the hole");
    let one = PI * 16.0 * 10.0;
    assert!(rel_close(part_volume(&s), PLATE - 3.0 * one, 1e-9));

    explode(&mut s, "RectPattern.1");
    ok(&mut s, "explode");
    assert_eq!(errors(&s), Vec::new());
    assert!(try_id(&s, "RectPattern.1").is_none());
    assert!(rel_close(part_volume(&s), PLATE - 3.0 * one, 1e-9));

    // One of them becomes wider, the others stay.
    let second = id(&s, "Hole.2");
    s.activate(second);
    length(&mut s, "f_hole_diameter", 12.0);
    ok(&mut s, "a wider hole");
    let wide = PI * 36.0 * 10.0;
    assert!(rel_close(part_volume(&s), PLATE - 2.0 * one - wide, 1e-9));
    let back = reopen(&s);
    assert!(rel_close(
        part_volume(&back),
        PLATE - 2.0 * one - wide,
        1e-9
    ));
}

#[test]
fn rounded_bosses_on_a_circle_keep_their_place() {
    let mut s = plate();
    sketch_on_face(&mut s, v3(0.0, 0.0, 10.0));
    rectangle(&mut s, v2(15.0, -4.0), v2(25.0, 4.0));
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 6.0);
    fillet(&mut s, &[v3(25.0, 0.0, 16.0)], 2.0).expect("the boss is rounded");
    s.click_empty();
    click_named(&mut s, "Pad.2");
    let round = id(&s, "EdgeFillet.1");
    s.click(round, true);
    run(&mut s, "circ_pattern");
    s.click_frame(FrameRef::origin(FramePart::Z), false);
    choose(&mut s, "f_cp_mode", "cp_mode_complete_crown");
    integer(&mut s, "f_cp_instances", 4);
    ok(&mut s, "four bosses");
    // A later fillet on an edge of the second boss, at (0, 15).
    fillet(&mut s, &[v3(0.0, 15.0, 16.0)], 1.0).expect("an edge of a copy is rounded");
    let before = part_volume(&s);

    explode(&mut s, "CircPattern.1");
    ok(&mut s, "explode");
    assert_eq!(errors(&s), Vec::new());
    assert!(rel_close(part_volume(&s), before, 1e-9));
    // The rounded end of the boss at the left still lies there.
    let turned = (4.0f64 - 1.0).sqrt();
    click_face(&mut s, v3(-23.0 - turned, 0.0, 15.0), false);

    // One undo step.
    s.run("undo");
    assert!(try_id(&s, "CircPattern.1").is_some());
    assert!(rel_close(part_volume(&s), before, 1e-12));
}

#[test]
fn what_cannot_be_exploded_is_named() {
    let mut s = plate();
    sketch_on_face(&mut s, v3(0.0, 0.0, 10.0));
    circle(&mut s, v2(30.0, 0.0), 6.0);
    let sketch = exit(&mut s);
    let boss = pad(&mut s, sketch, 5.0);
    s.click_empty();
    run(&mut s, "part_mirror");
    click_named(&mut s, "yz plane");
    activate_box(&mut s, "f_mirror_objects");
    s.click(boss, false);
    ok(&mut s, "mirror");
    for (name, key) in [
        ("Mirror.1", "err_explode_mirror"),
        ("Pad.2", "err_explode_no_pattern"),
    ] {
        explode(&mut s, name);
        let why = note(&s, "f_explode_state").expect("the note says why");
        assert!(why.contains(name), "{why}");
        s.ok();
        assert_eq!(s.error, Some(key));
        s.cancel();
    }
}

#[test]
fn an_axis_system_by_numbers_carries_a_block() {
    let mut s = Session::new();
    run(&mut s, "axis_system");
    choose(&mut s, "f_as_type", "as_type_euler");
    for (key, mm) in [
        ("f_as_at_x", 10.0),
        ("f_as_at_y", 20.0),
        ("f_as_at_z", 30.0),
    ] {
        length(&mut s, key, mm);
    }
    // X turns to y; then about that X, Z turns to x and Y to z.
    angle(&mut s, "f_as_angle1", 90.0);
    angle(&mut s, "f_as_angle2", 90.0);
    ok(&mut s, "axis system");
    let system = last(&s);
    s.click_empty();
    run(&mut s, "sketch");
    s.click_frame(FrameRef::of(system, FramePart::Xy), false);
    rectangle(&mut s, v2(0.0, 0.0), v2(4.0, 6.0));
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 8.0);
    let part = id(&s, "PartBody");
    let (lo, hi) = (v3(10.0, 20.0, 30.0), v3(18.0, 24.0, 36.0));
    assert_box(&s, part, lo, hi, 1e-9);
    assert_box(&reopen(&s), part, lo, hi, 1e-9);
}
