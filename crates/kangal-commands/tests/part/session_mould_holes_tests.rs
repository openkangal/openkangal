// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mould Holes (docs/design/mould-details.md) in the session: a block 100 x 60
//! x 40 drilled for water and for pins.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::parts::*;
use crate::session::Session;
use std::f64::consts::PI;

const BLOCK: f64 = 100.0 * 60.0 * 40.0;

fn block() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(100.0, 60.0));
    let outline = exit(&mut s);
    pad(&mut s, outline, 40.0);
    s.click_empty();
    s
}

fn point_at(s: &mut Session, x: f64, y: f64, z: f64) -> FeatureId {
    s.click_empty();
    run(s, "ref_point");
    choose(s, "f_pt_type", "pt_type_coordinates");
    length(s, "f_pt_x", x);
    length(s, "f_pt_y", y);
    length(s, "f_pt_z", z);
    ok(s, "point");
    last(s)
}

/// A line in space between two points.
fn way(s: &mut Session, a: [f64; 3], b: [f64; 3]) -> FeatureId {
    let a = point_at(s, a[0], a[1], a[2]);
    let b = point_at(s, b[0], b[1], b[2]);
    s.click_empty();
    run(s, "ref_line");
    choose(s, "f_ln_type", "ln_type_point_point");
    s.click(a, false);
    s.click(b, false);
    ok(s, "line");
    last(s)
}

#[track_caller]
fn reads(s: &Session, key: &str, want: f64) {
    let FieldValue::Reading { value, .. } = row(s, key) else {
        panic!("{key} is no reading")
    };
    assert!((value - want).abs() < 3e-3, "{key}: {value} {want}");
}

#[track_caller]
fn left(s: &Session, body: &str, want: f64) {
    let body = id(s, body);
    assert_valid(s, body);
    let got = volume(s, body);
    assert!(
        (got - want).abs() < 1e-3 * (BLOCK - want).abs().max(1.0),
        "{got} {want}"
    );
}

/// A blind hole of 10 drilled 70 deep from one end, 15 below the upper face.
#[test]
fn water_runs_through_a_block() {
    let mut s = block();
    let line = way(&mut s, [20.0, 30.0, 20.0], [70.0, 30.0, 20.0]);
    s.click_empty();
    run(&mut s, "mould_holes");
    s.click(line, false);
    length(&mut s, "f_mh_diameter", 10.0);
    // The walls follow the diameter until they are typed.
    assert!(matches!(row(&s, "f_mh_wall"), FieldValue::Length(v) if (v - 15.0).abs() < 1e-9));
    reads(&s, "f_mh_to_face", 15.0);
    assert_eq!(note(&s, "f_mh_state"), None);
    length(&mut s, "f_mh_wall", 16.0);
    assert!(note(&s, "f_mh_state").is_some());
    length(&mut s, "f_mh_wall", 15.0);
    ok(&mut s, "water");
    left(&s, "PartBody", BLOCK - PI * 25.0 * 70.0);
    let again = reopen(&s);
    left(&again, "PartBody", BLOCK - PI * 25.0 * 70.0);
}

/// Two holes that cross 18 apart leave 8 between them.
#[test]
fn the_wall_between_two_holes_is_told() {
    let mut s = block();
    let a = way(&mut s, [0.0, 30.0, 11.0], [100.0, 30.0, 11.0]);
    let b = way(&mut s, [50.0, 0.0, 29.0], [50.0, 60.0, 29.0]);
    s.click_empty();
    run(&mut s, "mould_holes");
    s.click(a, false);
    s.click(b, false);
    length(&mut s, "f_mh_diameter", 10.0);
    choose(&mut s, "f_mh_from", "mh_from_both");
    reads(&s, "f_mh_to_hole", 8.0);
    // 6 to the lower and to the upper face, 15 asked for.
    reads(&s, "f_mh_to_face", 6.0);
    assert!(note(&s, "f_mh_state").is_some());
    length(&mut s, "f_mh_wall", 5.0);
    assert_eq!(note(&s, "f_mh_state"), None);
    assert!(s.field_text("f_mh_circuit").starts_with('2'));
    ok(&mut s, "water");
    left(&s, "PartBody", BLOCK - PI * 25.0 * 160.0);
}

/// A block whose roof leans by 15 degrees and stands 40 high in its middle: a
/// pin of 6 there with a play of 0.1, fitted over 15. What the roof takes from
/// the pin on one side it gives on the other.
#[test]
fn pins_get_heads_of_the_face_they_push() {
    let mut s = Session::new();
    sketch_on(&mut s, "yz plane");
    let rise = 30.0 * 15f64.to_radians().tan();
    let corners = [
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 40.0 + rise],
        [0.0, 40.0 - rise],
    ];
    let corners = corners.map(|[y, z]| at(&s, v3(0.0, y, z)));
    polygon(&mut s, &corners);
    let outline = exit(&mut s);
    pad(&mut s, outline, 60.0);
    let place = point_at(&mut s, 30.0, 30.0, 0.0);
    s.click_empty();
    run(&mut s, "mould_holes");
    choose(&mut s, "f_mh_makes", "mh_pins");
    s.click(place, false);
    length(&mut s, "f_mh_diameter", 6.0);
    length(&mut s, "f_mh_play", 0.1);
    length(&mut s, "f_mh_guided", 15.0);
    length(&mut s, "f_mh_relief", 1.0);
    ok(&mut s, "holes for pins");
    let holes = last(&s);
    let area = |d: f64| PI * d * d / 4.0;
    let hole = area(6.1) * 15.0 + area(7.1) * 25.0;
    left(&s, "PartBody", 60.0 * 60.0 * 40.0 - hole);
    s.click_empty();
    run(&mut s, "mould_holes");
    choose(&mut s, "f_mh_makes", "mh_pin_bodies");
    s.click(holes, false);
    length(&mut s, "f_mh_behind", 20.0);
    length(&mut s, "f_mh_foot_diameter", 10.0);
    length(&mut s, "f_mh_foot_height", 4.0);
    // The head leans: something must keep the pin from turning.
    assert!(note(&s, "f_mh_state").is_some());
    flag(&mut s, "f_mh_flat", true);
    assert_eq!(note(&s, "f_mh_state"), None);
    ok(&mut s, "pins");
    let pins = id(&s, "Pins");
    assert_valid(&s, pins);
    // The flat side takes a piece off the foot.
    let half = (3.0f64 / 5.0).acos();
    let piece = 25.0 * (half - half.sin() * half.cos());
    let want = area(6.0) * 60.0 + (area(10.0) - piece) * 4.0;
    let got = volume(&s, pins);
    assert!((got - want).abs() < 1e-6 * want, "{got} {want}");
    // The holes stay: the pins are a body of their own.
    left(&s, "PartBody", 60.0 * 60.0 * 40.0 - hole);
    let again = reopen(&s);
    assert!((volume(&again, id(&again, "Pins")) - want).abs() < 1e-6 * want);
}
