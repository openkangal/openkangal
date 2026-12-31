// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weld Edge, driven like a user: a plate 100 x 60 x 10 whose long side is
//! bevelled, against volumes worked out by hand (docs/design/welds.md).

use crate::command::FieldValue;
use crate::doc::{ChamferMode, FeatureKind};
use crate::parts::*;
use crate::session::Session;

const PLATE: f64 = 60_000.0;

fn plate() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(100.0, 60.0));
    let sk = exit(&mut s);
    pad(&mut s, sk, 10.0);
    s.click_empty();
    s
}

fn left(s: &Session) -> f64 {
    let body = id(s, "PartBody");
    assert_valid(s, body);
    volume(s, body)
}

fn near(got: f64, expected: f64) {
    assert!(rel_close(got, expected, 1e-9), "{got} vs {expected}");
}

/// Is there a corner at the start of the side, `y` in from it and `z` up?
fn corner(s: &Session, y: f64, z: f64) -> bool {
    let at = v3(0.0, y, z);
    let shape = &s.cx.build.shapes[0];
    let mut all = shape.solid.vertices.iter();
    all.any(|v| v.distance(at) < 1e-6)
}

fn open(s: &mut Session, land: f64, degrees: f64) {
    run(s, "weld_edge");
    click_face(s, v3(50.0, 0.0, 5.0), false);
    length(s, "f_weld_edge_land", land);
    angle(s, "f_weld_edge_angle", degrees);
}

#[test]
fn a_v_takes_what_the_weld_fills() {
    let mut s = plate();
    run(&mut s, "weld_edge");
    s.ok();
    assert_eq!(s.error, Some("err_weld_edge_none"));
    // The wide face is no side of the plate.
    click_face(&mut s, v3(50.0, 30.0, 10.0), false);
    s.ok();
    assert_eq!(s.error, Some("err_weld_edge_narrow"));
    s.cancel();
    open(&mut s, 2.0, 30.0);
    ok(&mut s, "a V of 60 degrees");
    let off = PLATE - left(&s);
    let lean = 30f64.to_radians().tan();
    near(off, 0.5 * 64.0 * lean * 100.0);
    // 8 deep on the side, less on the face.
    assert!(corner(&s, 0.0, 2.0) && corner(&s, 8.0 * lean, 10.0));
    // Two such plates lose 36.950 mm2, what a V of 60 degrees holds.
    assert!((2.0 * off / 100.0 - 36.950).abs() < 1e-3);
    let made = &s.cx.doc.feature(id(&s, "WeldEdge.1")).unwrap().kind;
    assert!(matches!(made, FeatureKind::Chamfer(c) if c.mode == ChamferMode::TwoLengths));
    near(left(&reopen(&s)), PLATE - off);
}

#[test]
fn the_other_side_and_both_sides_are_bevelled() {
    let mut s = plate();
    open(&mut s, 2.0, 45.0);
    s.set_field("f_weld_edge_other", FieldValue::Bool(true));
    ok(&mut s, "a half V from below");
    near(PLATE - left(&s), 3200.0);
    assert!(corner(&s, 0.0, 8.0) && corner(&s, 8.0, 0.0));
    assert!(s.run("undo"));
    near(left(&s), PLATE);
    open(&mut s, 2.0, 30.0);
    choose(&mut s, "f_weld_edge_sides", "weld_edge_both");
    ok(&mut s, "a double V");
    // One plate: twice 4 deep.
    near(PLATE - left(&s), 16.0 * 30f64.to_radians().tan() * 100.0);
    assert!(corner(&s, 0.0, 4.0) && corner(&s, 0.0, 6.0));
    // Nothing would be left to bevel.
    assert!(s.run("undo"));
    open(&mut s, 10.0, 30.0);
    s.ok();
    assert_eq!(s.error, Some("err_weld_edge_value"));
}
