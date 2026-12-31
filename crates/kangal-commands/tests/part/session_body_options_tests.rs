// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several bodies in one boolean and another operation for an old one, and
//! a Multi-sections Solid along a guide or a spine
//! (docs/design/part-options.md §5 and §6).

use super::rib_tests::{line, rect, sketch, v, XY, ZX};
use crate::doc::FeatureId;
use crate::parts::*;
use crate::session::Session;

fn block(s: &mut Session, x: f64, y: f64, w: f64, d: f64, h: f64) {
    sketch_on(s, "xy plane");
    rectangle(s, v2(x, y), v2(x + w, y + d));
    let sk = exit(s);
    pad(s, sk, h);
}

/// A plate of 100 x 40 x 10 in PartBody and two bars of 10 x 60 x 20 across
/// it in bodies of their own.
fn plate_and_bars(s: &mut Session) -> [FeatureId; 3] {
    block(s, 0.0, 0.0, 100.0, 40.0, 10.0);
    let plate = id(s, "PartBody");
    let mut bars = [plate; 2];
    for (bar, x) in bars.iter_mut().zip([20.0, 70.0]) {
        s.click_empty();
        run(s, "insert_body");
        *bar = last(s);
        block(s, x, -10.0, 10.0, 60.0, 20.0);
    }
    [plate, bars[0], bars[1]]
}

#[test]
fn two_bodies_are_taken_out_of_a_plate_at_once_and_then_added() {
    let mut s = Session::new();
    let [plate, a, b] = plate_and_bars(&mut s);
    s.click_empty();
    run(&mut s, "boolean_remove");
    s.click(a, false);
    s.click(plate, false);
    let undos = s.cx.doc.state.features.len();
    activate_box(&mut s, "f_bool_others");
    s.click(b, false);
    ok(&mut s, "remove two bodies");
    assert_eq!(feature_count(&s), undos + 2, "a feature for each");
    assert_valid(&s, plate);
    assert_volume(&s, plate, 40000.0 - 2.0 * 10.0 * 40.0 * 10.0, 1e-9);
    // One undo step.
    s.run("undo");
    assert_eq!(feature_count(&s), undos);
    s.run("redo");

    // The last one becomes an Add without being made again.
    let second = last(&s);
    s.activate(second);
    assert!(!has_row(&s, crate::command::MORE));
    choose(&mut s, "f_bool_operation", "f_bool_add");
    ok(&mut s, "add instead");
    assert_valid(&s, plate);
    assert_volume(
        &s,
        plate,
        40000.0 - 4000.0 + 10.0 * 60.0 * 20.0 - 10.0 * 40.0 * 10.0,
        1e-9,
    );
}

#[test]
fn a_body_twice_in_the_boxes_is_said_before_ok() {
    let mut s = Session::new();
    let [plate, a, _] = plate_and_bars(&mut s);
    s.click_empty();
    run(&mut s, "boolean_add");
    s.click(a, false);
    s.click(plate, false);
    activate_box(&mut s, "f_bool_others");
    s.click(a, false);
    assert!(note(&s, "f_bool_state").is_some());
    s.ok();
    assert_eq!(s.error, Some("err_bool_twice"));
}

/// Squares of 20 mm at z = 0 and 10 mm at z = 40.
fn sections(s: &mut Session) -> [FeatureId; 2] {
    let low = sketch(s, XY, &rect(v(-10.0, -10.0), v(10.0, 10.0)));
    s.click_empty();
    run(s, "ref_plane");
    click_named(s, "xy plane");
    length(s, "f_pl_offset", 40.0);
    ok(s, "plane");
    let plane = name(s, last(s));
    sketch_on(s, &plane);
    rectangle(s, v2(-5.0, -5.0), v2(5.0, 5.0));
    let high = exit(s);
    [low, high]
}

fn loft_with(s: &mut Session, sections: [FeatureId; 2], key: &str, curve: FeatureId) {
    s.click_empty();
    run(s, "multi_sections");
    for id in sections {
        s.click(id, false);
    }
    activate_box(s, key);
    s.click(curve, false);
    ok(s, key);
}

/// The frustum between the squares.
const FRUSTUM: f64 = 40.0 / 3.0 * (400.0 + 100.0 + 200.0);

#[test]
fn a_straight_spine_gives_the_solid_between_the_sections() {
    let mut s = Session::new();
    let ends = sections(&mut s);
    // In zx the sketch's u is z.
    let spine = sketch(&mut s, ZX, &[line(v(0.0, 0.0), v(40.0, 0.0))]);
    loft_with(&mut s, ends, "f_ms_spine", spine);
    let body = id(&s, "PartBody");
    assert_valid(&s, body);
    assert_volume(&s, body, FRUSTUM, 1e-3);
}

#[test]
fn a_guide_on_the_side_is_followed() {
    let mut s = Session::new();
    let ends = sections(&mut s);
    let guide = sketch(&mut s, ZX, &[line(v(0.0, 10.0), v(40.0, 5.0))]);
    loft_with(&mut s, ends, "f_ms_guides", guide);
    let body = id(&s, "PartBody");
    assert_valid(&s, body);
    assert_volume(&s, body, FRUSTUM, 1e-3);
}
