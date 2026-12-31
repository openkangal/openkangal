// SPDX-License-Identifier: AGPL-3.0-or-later
//! Measure Item on a wall and on a flat face (docs/design/measure.md, "Wall
//! thickness" and "Area moments").

use crate::command::{split_more, FieldValue};
use crate::common::plates::{face_where, field, id_of, is_cylinder, plane_face, plate_with_hole};
use crate::parts::*;
use crate::session::Session;
use glam::DVec3;

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6 * (1.0 + b.abs()), "{a} vs {b}");
}

fn reading(s: &Session, key: &str) -> f64 {
    match field(s, key) {
        FieldValue::Reading { value, .. } => value,
        other => panic!("{key}: {other:?}"),
    }
}

fn shows(s: &Session, key: &str) -> bool {
    s.dialog().unwrap().iter().any(|f| f.key == key)
}

fn click_face_at(s: &mut Session, p: DVec3) {
    let (body, face) = face_at(s, p);
    s.click_sub_at(body, face, p, false);
}

/// A tube of the radii 20 and 16, 60 high.
fn tube() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(0.0, 0.0), 20.0);
    circle(&mut s, v2(0.0, 0.0), 16.0);
    let rings = exit(&mut s);
    pad(&mut s, rings, 60.0);
    s.click_empty();
    s
}

#[test]
fn a_click_on_a_tube_reads_its_wall() {
    let mut s = tube();
    assert!(s.run("measure_item"));
    click_face_at(&mut s, v3(12.0, 16.0, 25.0));
    near(reading(&s, "f_m_wall"), 4.0);
    // The sides are parallel: a ball would say the same.
    assert!(!shows(&s, "f_m_wall_ball"));
    let overlay = s.overlay();
    let [a, b] = overlay.lines[0];
    assert!(a.distance(v3(12.0, 16.0, 25.0)) < 1e-6, "{a}");
    assert!(b.distance(v3(9.6, 12.8, 25.0)) < 1e-6, "{b}");
    // From the inside it is the same wall.
    click_face_at(&mut s, v3(0.0, -16.0, 30.0));
    near(reading(&s, "f_m_wall"), 4.0);
    s.set_field("f_m_wall_look", FieldValue::Bool(true));
    near(reading(&s, "f_m_wall_least"), 4.0);
    // Its end is a ring.
    click_face_at(&mut s, v3(18.0, 0.0, 60.0));
    near(reading(&s, "f_m_wall"), 60.0);
    let ring = std::f64::consts::PI / 4.0 * (20f64.powi(4) - 16f64.powi(4));
    near(reading(&s, "f_m_moment_1"), ring);
    near(reading(&s, "f_m_moment_2"), ring);
    near(reading(&s, "f_m_moment_polar"), 2.0 * ring);
}

#[test]
fn a_leaning_plate_has_a_smaller_ball_than_it_is_across() {
    let lean = 10f64.to_radians();
    let high = |x: f64| x * lean.tan();
    let mut s = Session::new();
    // In the yz plane: y along the plate, z up.
    sketch_on(&mut s, "yz plane");
    let outline = [
        v2(40.0, 0.0),
        v2(140.0, 0.0),
        v2(140.0, high(140.0)),
        v2(40.0, high(40.0)),
    ];
    polygon(&mut s, &outline);
    let sketch = exit(&mut s);
    pad(&mut s, sketch, 50.0);
    s.click_empty();
    assert!(s.run("measure_item"));
    click_face_at(&mut s, v3(25.0, 90.0, 0.0));
    near(reading(&s, "f_m_wall"), high(90.0));
    near(reading(&s, "f_m_wall_ball"), 180.0 * (0.5 * lean).tan());
    s.set_field("f_m_wall_look", FieldValue::Bool(true));
    near(reading(&s, "f_m_wall_least"), high(40.0));
}

#[test]
fn the_section_of_a_plate_stands_under_more() {
    let mut s = plate_with_hole();
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("measure_item"));
    // Without a place on it, a face has no wall reading.
    let top = plane_face(&s, DVec3::Z, DVec3::new(0.0, 0.0, 20.0));
    s.click_sub(body, top, false);
    assert!(!shows(&s, "f_m_wall") && !shows(&s, "f_m_wall_look"));
    let rows = s.dialog().unwrap();
    let (basic, more) = split_more(&rows);
    assert!(basic.iter().all(|f| f.key != "f_m_moment_1"));
    assert!(more.iter().any(|f| f.key == "f_m_moment_1"));
    let disc = std::f64::consts::PI / 4.0 * 10f64.powi(4);
    near(
        reading(&s, "f_m_moment_1"),
        50.0 * 80f64.powi(3) / 12.0 - disc,
    );
    s.set_field("f_m_filled", FieldValue::Bool(true));
    near(reading(&s, "f_m_moment_1"), 50.0 * 80f64.powi(3) / 12.0);
    near(reading(&s, "f_m_moment_2"), 80.0 * 50f64.powi(3) / 12.0);
    near(reading(&s, "f_m_area_filled"), 4000.0);
    let axis = field(&s, "f_m_moment_axis_1").reading_text().unwrap();
    assert_eq!(axis, "(0, 1, 0)");
    // The wall of the hole has no moments.
    let hole = face_where(&s, is_cylinder);
    s.click_sub(body, hole, false);
    assert!(!shows(&s, "f_m_moment_1") && !shows(&s, "f_m_filled"));
}
