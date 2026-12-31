// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bottom of a hole up to a limit, a taper by its second diameter and
//! the tolerance of the diameter (docs/design/features.md §8), on blocks
//! whose undersides are not flat, against their closed-form volumes.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind, Hole, HoleTolerance};
use crate::parts::*;
use crate::session::Session;
use glam::DVec3;
use std::f64::consts::PI;

fn part_volume(s: &Session) -> f64 {
    let body = id(s, "PartBody");
    assert_valid(s, body);
    volume(s, body)
}

fn near(got: f64, expected: f64) {
    assert!(rel_close(got, expected, 1e-6), "{got} vs {expected}");
}

/// A block 40 deep (y from -20 to 20) of the outline `points` (x, z).
fn block(s: &mut Session, points: &[(f64, f64)]) -> f64 {
    sketch_on(s, "zx plane");
    let outline: Vec<_> = points.iter().map(|&(x, z)| at(s, v3(x, 0.0, z))).collect();
    polygon(s, &outline);
    let sk = exit(s);
    start_on(s, "pad", sk);
    length(s, "f_length", 20.0);
    flag(s, "f_mirrored", true);
    ok(s, "pad");
    part_volume(s)
}

/// Opens Hole on the top face at `at`.
fn hole_at(s: &mut Session, at: DVec3) {
    s.click_empty();
    run(s, "hole");
    click_face(s, at, false);
}

fn data(s: &Session, id: FeatureId) -> Hole {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Hole(h) => h.clone(),
        k => panic!("not a hole: {k:?}"),
    }
}

#[test]
fn a_hole_up_to_a_slanted_plane_has_the_bottom_it_is_given() {
    // The underside rises by 0.2 per mm: 15 mm of material at x = 25.
    let mut s = Session::new();
    let whole = block(
        &mut s,
        &[(0.0, 0.0), (50.0, 10.0), (50.0, 20.0), (0.0, 20.0)],
    );
    let r = 5.0;
    hole_at(&mut s, v3(25.0, 0.0, 20.0));
    choose(&mut s, "f_hole_type", "ht_simple");
    length(&mut s, "f_hole_diameter", 2.0 * r);
    choose(&mut s, "f_hole_extension", "lt_up_to_next");
    // Trimmed, as such holes always were: right through.
    assert!(matches!(
        row(&s, "f_hole_bottom"),
        FieldValue::Choice { options, selected } if options[selected] == "hb_trimmed"
    ));
    ok(&mut s, "a trimmed hole");
    let made = last(&s);
    near(part_volume(&s), whole - PI * r * r * 15.0);
    // Flat at the axis: the deeper half keeps its wedge, slope * 2 r^3 / 3.
    s.activate(made);
    choose(&mut s, "f_hole_bottom", "hb_flat");
    ok(&mut s, "a flat hole");
    let kept = 0.2 * 2.0 * r.powi(3) / 3.0;
    near(part_volume(&s), whole - PI * r * r * 15.0 + kept);
    assert!(data(&s, made).own_bottom);
    near(part_volume(&reopen(&s)), whole - PI * r * r * 15.0 + kept);
}

#[test]
fn a_drill_point_lies_beyond_the_limit() {
    // A step at z = 8 beside a block 20 high; the hole stops at its height.
    let mut s = Session::new();
    let points = [
        (0.0, 0.0),
        (60.0, 0.0),
        (60.0, 8.0),
        (30.0, 8.0),
        (30.0, 20.0),
        (0.0, 20.0),
    ];
    let whole = block(&mut s, &points);
    hole_at(&mut s, v3(15.0, 0.0, 20.0));
    length(&mut s, "f_hole_diameter", 6.0);
    choose(&mut s, "f_hole_extension", "lt_up_to_plane");
    click_face(&mut s, v3(45.0, 0.0, 8.0), false);
    choose(&mut s, "f_hole_bottom", "hb_v");
    angle(&mut s, "f_hole_bottom_angle", 120.0);
    ok(&mut s, "a drilled hole");
    let point = 3.0 / 60f64.to_radians().tan();
    near(part_volume(&s), whole - PI * 9.0 * (12.0 + point / 3.0));
}

#[test]
fn a_flat_hole_ends_over_a_step_where_a_trimmed_one_cannot() {
    // The underside is at z = 0 up to x = 30 and at z = 5 beyond.
    let mut s = Session::new();
    let points = [
        (0.0, 0.0),
        (30.0, 0.0),
        (30.0, 5.0),
        (60.0, 5.0),
        (60.0, 20.0),
        (0.0, 20.0),
    ];
    let whole = block(&mut s, &points);
    hole_at(&mut s, v3(31.0, 0.0, 20.0));
    length(&mut s, "f_hole_diameter", 8.0);
    choose(&mut s, "f_hole_extension", "lt_up_to_next");
    s.ok();
    assert_eq!(s.error, Some("err_hole_limit_several"));
    choose(&mut s, "f_hole_bottom", "hb_flat");
    ok(&mut s, "a flat hole over the step");
    near(part_volume(&s), whole - PI * 16.0 * 15.0);
}

#[test]
fn a_taper_given_by_its_second_diameter() {
    let mut s = Session::new();
    let whole = block(
        &mut s,
        &[(0.0, 0.0), (50.0, 0.0), (50.0, 20.0), (0.0, 20.0)],
    );
    hole_at(&mut s, v3(25.0, 0.0, 20.0));
    choose(&mut s, "f_hole_type", "ht_tapered");
    length(&mut s, "f_hole_diameter", 10.0);
    length(&mut s, "f_hole_depth", 12.0);
    choose(&mut s, "f_hole_taper_by", "htb_diameter");
    length(&mut s, "f_hole_end_diameter", 11.0);
    s.ok();
    assert_eq!(s.error, Some("err_hole_end_diameter"));
    length(&mut s, "f_hole_end_diameter", 6.0);
    ok(&mut s, "a tapered hole");
    let made = last(&s);
    // A frustum: h (R^2 + R r + r^2) / 3.
    near(part_volume(&s), whole - PI * 12.0 * 49.0 / 3.0);
    // Through the block it has that diameter at the underside.
    s.activate(made);
    choose(&mut s, "f_hole_extension", "lt_up_to_last");
    ok(&mut s, "a tapered through hole");
    near(part_volume(&s), whole - PI * 20.0 * 49.0 / 3.0);
}

#[test]
fn a_tolerance_is_said_and_kept_and_not_modelled() {
    let mut s = Session::new();
    let whole = block(
        &mut s,
        &[(0.0, 0.0), (50.0, 0.0), (50.0, 20.0), (0.0, 20.0)],
    );
    hole_at(&mut s, v3(25.0, 0.0, 20.0));
    length(&mut s, "f_hole_diameter", 25.0);
    length(&mut s, "f_hole_depth", 10.0);
    choose(&mut s, "f_hole_tolerance", "htol_class");
    let sizes = note(&s, "f_hole_tolerance_limits");
    assert_eq!(sizes.as_deref(), Some("25.000 .. 25.021 mm"));
    s.set_field_text("f_hole_tolerance_class", "g6");
    s.ok();
    assert_eq!(s.error, Some("err_hole_tolerance_class"));
    s.set_field_text("f_hole_tolerance_class", "H8");
    ok(&mut s, "a hole with a tolerance");
    let made = last(&s);
    near(part_volume(&s), whole - PI * 12.5 * 12.5 * 10.0);
    let back = reopen(&s);
    let class = HoleTolerance::Class("H8".into());
    assert_eq!(data(&back, made).tolerance, Some(class));
}
