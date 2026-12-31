// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unequal spacing, staggered rows and the rotation of patterns
//! (docs/design/part-options.md §4), on pegs of a board.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::parts::*;
use crate::session::Session;
use glam::DVec3;
use std::f64::consts::PI;

const R: f64 = 2.0;
const PEG: f64 = PI * R * R * 10.0;

/// A peg of radius 2 at (`x`, `y`), 10 high.
fn peg(s: &mut Session, x: f64, y: f64) -> FeatureId {
    sketch_on(s, "xy plane");
    circle(s, v2(x, y), R);
    let sk = exit(s);
    pad(s, sk, 10.0)
}

fn body(s: &Session) -> FeatureId {
    id(s, "PartBody")
}

fn check(s: &Session, pegs: f64, lo: DVec3, hi: DVec3) {
    assert_valid(s, body(s));
    assert_volume(s, body(s), pegs * PEG, 1e-6);
    assert_box(s, body(s), lo, hi, 1e-6);
}

/// A rectangular pattern of the last peg along x: `n` instances, 10 apart.
fn start_rect(s: &mut Session, peg: FeatureId, n: i64) {
    s.click_empty();
    s.click(peg, false);
    run(s, "rect_pattern");
    choose(s, "f_pat_mode1", "pat_mode_instances_spacing");
    integer(s, "f_pat_instances1", n);
    length(s, "f_pat_spacing1", 10.0);
    activate_box(s, "f_pat_reference1");
    // The normal of yz is x.
    click_named(s, "yz plane");
}

fn second_direction(s: &mut Session, n: i64, spacing: f64) {
    choose(s, "f_pat_mode2", "pat_mode_instances_spacing");
    integer(s, "f_pat_instances2", n);
    length(s, "f_pat_spacing2", spacing);
    activate_box(s, "f_pat_reference2");
    click_named(s, "zx plane");
}

#[test]
fn an_unequal_spacing_moves_the_pegs_after_it() {
    let mut s = Session::new();
    let first = peg(&mut s, 0.0, 0.0);
    start_rect(&mut s, first, 4);
    choose(&mut s, "f_pat_mode1", "pat_mode_unequal");
    // The second spacing, 25 instead of 10.
    integer(&mut s, "f_pat_gap1", 2);
    length(&mut s, "f_pat_step1", 25.0);
    ok(&mut s, "unequal pattern");
    let made = last(&s);
    let ends = (v3(-R, -R, 0.0), v3(45.0 + R, R, 10.0));
    check(&s, 4.0, ends.0, ends.1);
    let back = reopen(&s);
    check(&back, 4.0, ends.0, ends.1);
    // Edited: the row shows the spacing typed; the others stay.
    s.activate(made);
    integer(&mut s, "f_pat_gap1", 2);
    assert_eq!(row(&s, "f_pat_step1"), FieldValue::Length(25.0));
    integer(&mut s, "f_pat_gap1", 3);
    assert_eq!(row(&s, "f_pat_step1"), FieldValue::Length(10.0));
    length(&mut s, "f_pat_step1", 6.0);
    ok(&mut s, "edited");
    check(&s, 4.0, ends.0, v3(41.0 + R, R, 10.0));
    s.run("undo");
    check(&s, 4.0, ends.0, ends.1);
}

#[test]
fn a_spacing_of_nothing_says_why() {
    let mut s = Session::new();
    let first = peg(&mut s, 0.0, 0.0);
    start_rect(&mut s, first, 3);
    choose(&mut s, "f_pat_mode1", "pat_mode_unequal");
    s.set_field("f_pat_step1", FieldValue::Length(0.0));
    assert!(try_ok(&mut s).is_err());
}

#[test]
fn staggered_rows_make_a_triangular_grid() {
    let mut s = Session::new();
    let first = peg(&mut s, 0.0, 0.0);
    start_rect(&mut s, first, 4);
    second_direction(&mut s, 3, 9.0);
    choose(&mut s, "f_pat_stagger", "stagger_half");
    ok(&mut s, "staggered pattern");
    // The middle row ends half a spacing further.
    check(&s, 12.0, v3(-R, -R, 0.0), v3(35.0 + R, 18.0 + R, 10.0));
    let made = last(&s);
    s.activate(made);
    choose(&mut s, "f_pat_stagger", "stagger_step");
    assert_eq!(row(&s, "f_pat_stagger_step"), FieldValue::Length(5.0));
    length(&mut s, "f_pat_stagger_step", 3.0);
    ok(&mut s, "by a distance");
    check(&s, 12.0, v3(-R, -R, 0.0), v3(33.0 + R, 18.0 + R, 10.0));
}

#[test]
fn the_rotation_angle_turns_both_directions() {
    let mut s = Session::new();
    let first = peg(&mut s, 0.0, 0.0);
    start_rect(&mut s, first, 3);
    second_direction(&mut s, 2, 15.0);
    angle(&mut s, "f_pat_rotation", 30.0);
    ok(&mut s, "turned pattern");
    let (c, d) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    check(
        &s,
        6.0,
        v3(-15.0 * d - R, -R, 0.0),
        v3(20.0 * c + R, 20.0 * d + 15.0 * c + R, 10.0),
    );
    // Double-clicked: More is open, the angle is there.
    let made = last(&s);
    s.activate(made);
    assert_eq!(
        row(&s, "f_pat_rotation"),
        FieldValue::Angle(30f64.to_radians())
    );
    s.cancel();
}

#[test]
fn unequal_angles_about_an_axis() {
    let mut s = Session::new();
    let first = peg(&mut s, 30.0, 0.0);
    s.click_empty();
    s.click(first, false);
    run(&mut s, "circ_pattern");
    choose(&mut s, "f_cp_mode", "cp_mode_unequal");
    integer(&mut s, "f_cp_instances", 3);
    angle(&mut s, "f_cp_angle", 90.0);
    activate_box(&mut s, "f_cp_axis");
    // The peg's own side gives a parallel axis only: take the part's.
    s.click_frame(
        crate::reference::FrameRef::origin(crate::reference::FramePart::Z),
        false,
    );
    integer(&mut s, "f_cp_gap", 1);
    angle(&mut s, "f_cp_step", 180.0);
    ok(&mut s, "unequal circular pattern");
    // At 0, 180 and 270 degrees.
    check(
        &s,
        3.0,
        v3(-30.0 - R, -30.0 - R, 0.0),
        v3(30.0 + R, R, 10.0),
    );
    let FeatureKind::CircPattern(p) = &s.cx.doc.feature(last(&s)).unwrap().kind else {
        panic!("a circular pattern")
    };
    assert_eq!(p.steps, [PI]);
}

/// Pegs round an axis in three rows, the middle one turned by half a
/// spacing: 45 degrees on, a peg has its centre on the diagonal.
#[test]
fn rows_along_the_axis_are_staggered() {
    let mut s = Session::new();
    let first = peg(&mut s, 20.0, 0.0);
    s.click_empty();
    s.click(first, false);
    run(&mut s, "circ_pattern");
    choose(&mut s, "f_cp_mode", "cp_mode_complete_crown");
    integer(&mut s, "f_cp_instances", 4);
    activate_box(&mut s, "f_cp_axis");
    let z = crate::reference::FrameRef::origin(crate::reference::FramePart::Z);
    s.click_frame(z, false);
    integer(&mut s, "f_cp_axial_rows", 3);
    length(&mut s, "f_cp_axial_spacing", 15.0);
    s.set_field("f_cp_axial_staggered", FieldValue::Bool(true));
    ok(&mut s, "rows along the axis");
    let out = 20.0 + R;
    check(&s, 12.0, v3(-out, -out, 0.0), v3(out, out, 40.0));
    let made = last(&s);
    // Alone the turned row reaches less far to the side.
    s.activate(made);
    integer(&mut s, "f_cp_axial_rows", 2);
    length(&mut s, "f_cp_axial_spacing", -15.0);
    length(&mut s, "f_cp_axial_outward", 10.0);
    ok(&mut s, "two rows");
    let far = 30.0 / 2f64.sqrt() + R;
    check(&s, 8.0, v3(-far, -far, -15.0), v3(far, far, 10.0));
    let back = reopen(&s);
    check(&back, 8.0, v3(-far, -far, -15.0), v3(far, far, 10.0));
    s.activate(made);
    length(&mut s, "f_cp_axial_spacing", 0.0);
    assert!(try_ok(&mut s).is_err());
}
