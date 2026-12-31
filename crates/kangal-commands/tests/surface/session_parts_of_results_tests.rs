// SPDX-License-Identifier: AGPL-3.0-or-later
//! Join with faces left out, the complement of an Extract, a Boundary between
//! points (docs/design/surface-options.md §15).

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::steps::*;
use kangal_kernel::measure::sheet_properties;

/// Three sides of a channel over x from 0 to 60, 20 deep, 30 long in z.
fn channel(s: &mut Session) -> FeatureId {
    let points = [v(0.0, 20.0), v(0.0, 0.0), v(60.0, 0.0), v(60.0, 20.0)];
    wall(s, "xy plane", &run_of_lines(&points), 30.0)
}

fn area(s: &Session, f: FeatureId) -> f64 {
    sheet_properties(sheet(s, f)).unwrap().area
}

#[test]
fn a_join_leaves_faces_out() {
    let mut s = Session::new();
    let one = channel(&mut s);
    let points = [v(60.0, 20.0), v(90.0, 20.0)];
    let two = wall(&mut s, "xy plane", &run_of_lines(&points), 30.0);
    assert!(s.run("gsd_join"));
    s.click(one, false);
    s.click(two, false);
    into_box(&mut s, "f_join_left_out");
    click_face(&mut s, one, p3(0.0, 10.0, 15.0));
    let join = ok(&mut s);
    near(area(&s, join), 30.0 * (60.0 + 20.0 + 30.0));
    assert_eq!(sheet(&s, join).faces.len(), 3);
    let mut opened = round_trip(&mut s, join);
    // The angle of Check tangency: the walls are square to each other.
    opened.activate(join);
    opened.set_field("f_gsd_tangency", FieldValue::Bool(true));
    opened.ok();
    assert!(opened.error.is_some());
    opened.error = None;
    opened.set_field("f_join_angle", FieldValue::Angle(1.7));
    opened.ok();
    assert_eq!(opened.error, None);
    near(area(&opened, join), 30.0 * 110.0);
}

#[test]
fn an_extract_of_everything_but_one_face() {
    let mut s = Session::new();
    let channel = channel(&mut s);
    assert!(s.run("gsd_extract"));
    click_face(&mut s, channel, p3(30.0, 0.0, 15.0));
    s.set_field("f_extract_complement", FieldValue::Bool(true));
    // The two sides do not touch: two pieces in one surface.
    let sides = ok(&mut s);
    near(area(&s, sides), 2.0 * 20.0 * 30.0);
    round_trip(&mut s, sides);
}

#[test]
fn a_boundary_between_two_points() {
    let mut s = Session::new();
    let channel = channel(&mut s);
    let a = point_at(&mut s, p3(10.0, 0.0, 30.0));
    let b = point_at(&mut s, p3(50.0, 0.0, 30.0));
    assert!(s.run("gsd_boundary"));
    s.click(channel, false);
    into_box(&mut s, "f_boundary_limit1");
    s.click(a, false);
    s.click(b, false);
    let rim = ok(&mut s);
    s.click_empty();
    round_trip(&mut s, rim);
    // The whole rim is 2 (100 + 30) long; the points are 40 apart.
    let one = wire_length(&s, rim);
    s.activate(rim);
    s.set_field("f_boundary_other_part", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let other = wire_length(&s, rim);
    near(one + other, 260.0);
    near(one.min(other), 40.0);
}
