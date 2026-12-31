// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Hole and Thread/Tap do beyond one hole on one face
//! (docs/design/hole-extras.md): several holes by clicks, recesses at both
//! ends, a flat on leaning ground, the play of printed holes, the part's own
//! threads, one thread on several faces and the list of holes.

use crate::doc::{FeatureKind, ThreadStandard};
use crate::parts::*;
use crate::session::Session;
use std::f64::consts::PI;

/// A block with a corner at the origin.
fn block(s: &mut Session, x: f64, y: f64, z: f64) {
    sketch_on(s, "xy plane");
    rectangle(s, v2(0.0, 0.0), v2(x, y));
    let sk = exit(s);
    pad(s, sk, z);
}

fn part_volume(s: &Session) -> f64 {
    let body = id(s, "PartBody");
    assert_valid(s, body);
    volume(s, body)
}

fn near(got: f64, expected: f64) {
    assert!(rel_close(got, expected, 1e-6), "{got} vs {expected}");
}

/// The rows of the window of holes, cell by cell.
fn listed(s: &mut Session) -> Vec<Vec<String>> {
    s.click_empty();
    run(s, "hole_list");
    let rows = s.list_rows("f_hl_list");
    let cells = |r: &crate::command::ListRow| {
        let text = r.text.clone().unwrap_or_default();
        text.split('\t').map(str::to_owned).collect()
    };
    let out = rows.iter().map(cells).collect();
    s.cancel();
    out
}

#[test]
fn six_clicks_make_six_holes_in_one_row() {
    let mut s = Session::new();
    block(&mut s, 100.0, 60.0, 12.0);
    let at = |k: usize| {
        v3(
            15.0 + 30.0 * (k % 3) as f64,
            15.0 + 30.0 * (k / 3) as f64,
            12.0,
        )
    };
    let made = hole(&mut s, at(0), |s| {
        length(s, "f_hole_diameter", 8.0);
        choose(s, "f_hole_extension", "lt_up_to_last");
        flag(s, "f_hole_many", true);
        for k in 1..6 {
            click_face(s, at(k), false);
        }
    });
    let one = PI * 16.0 * 12.0;
    near(part_volume(&s), 72000.0 - 6.0 * one);
    let rows = listed(&mut s);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(&rows[0][..4], ["6", "Hole", "8", "through"]);
    near(part_volume(&reopen(&s)), 72000.0 - 6.0 * one);
    // A click into a hole while it is changed takes that one away.
    s.activate(made);
    click_face(&mut s, v3(30.0, 30.0, 12.0), false);
    ok(&mut s, "a seventh");
    near(part_volume(&s), 72000.0 - 7.0 * one);
}

#[test]
fn a_plate_gets_a_recess_at_both_ends() {
    let mut s = Session::new();
    block(&mut s, 60.0, 60.0, 20.0);
    hole(&mut s, v3(30.0, 30.0, 20.0), |s| {
        choose(s, "f_hole_type", "ht_counterbored");
        choose(s, "f_hole_extension", "lt_up_to_last");
        length(s, "f_hole_diameter", 11.0);
        length(s, "f_hole_head_diameter", 18.0);
        length(s, "f_hole_head_depth", 5.0);
        choose(s, "f_hole_far", "hf_bore");
        length(s, "f_hole_far_diameter", 18.0);
        length(s, "f_hole_far_depth", 5.0);
    });
    near(part_volume(&s), 72000.0 - 3495.021827);
    // The head 2 under the face: that much more of its cylinder.
    s.activate(last(&s));
    length(&mut s, "f_hole_under", 2.0);
    ok(&mut s, "under the face");
    let more = PI * (81.0 - 30.25) * 2.0;
    near(part_volume(&s), 72000.0 - 3495.021827 - more);
}

#[test]
fn a_blind_hole_has_no_recess_at_a_far_end() {
    let mut s = Session::new();
    block(&mut s, 60.0, 60.0, 20.0);
    hole(&mut s, v3(30.0, 30.0, 20.0), |s| {
        assert!(!has_row(s, "f_hole_far"));
    });
}

#[test]
fn leaning_ground_is_cleared_flat() {
    // A wedge whose top leans 20 degrees; the drill stands upright.
    let mut s = Session::new();
    let rise = 20f64.to_radians().tan();
    sketch_on(&mut s, "zx plane");
    let p = plane(&s);
    let pts = [
        v3(-40.0, 0.0, 0.0),
        v3(40.0, 0.0, 0.0),
        v3(40.0, 0.0, 40.0 + 40.0 * rise),
        v3(-40.0, 0.0, 40.0 - 40.0 * rise),
    ];
    let pts: Vec<_> = pts.iter().map(|q| p.project(*q)).collect();
    polygon(&mut s, &pts);
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    flag(&mut s, "f_mirrored", true);
    length(&mut s, "f_length", 40.0);
    ok(&mut s, "wedge");
    let before = part_volume(&s);
    near(before, 80.0 * 40.0 * 80.0);
    hole(&mut s, v3(0.0, 0.0, 40.0), |s| {
        length(s, "f_hole_diameter", 8.0);
        length(s, "f_hole_depth", 10.0);
        activate_box(s, "f_hole_direction");
        click_named(s, "xy plane");
        flag(s, "f_hole_flat_on", true);
        length(s, "f_hole_flat", 18.0);
        // The plane looks up: along it the hole runs out of the wedge.
        s.ok();
        assert_eq!(s.error, Some("err_hole_flat_outward"));
        flag(s, "f_reversed", true);
    });
    // The flat lies R tan 20 under the point and takes pi R^3 tan 20; the
    // hole goes on from it.
    let flat = PI * 9f64.powi(3) * rise;
    near(flat, 833.572290);
    let taken = before - part_volume(&s);
    near(taken, flat + PI * 16.0 * 10.0);
}

#[test]
fn the_play_of_the_part_widens_every_hole() {
    let mut s = Session::new();
    block(&mut s, 60.0, 30.0, 10.0);
    for x in [15.0, 45.0] {
        hole(&mut s, v3(x, 15.0, 10.0), |s| {
            length(s, "f_hole_diameter", 5.5);
            choose(s, "f_hole_extension", "lt_up_to_last");
        });
    }
    let taken = |d: f64| 2.0 * PI * d * d / 4.0 * 10.0;
    near(part_volume(&s), 18000.0 - taken(5.5));
    s.click_empty();
    run(&mut s, "hole_list");
    length(&mut s, "f_hole_play", 0.3);
    ok(&mut s, "the play");
    near(part_volume(&s), 18000.0 - taken(5.8));
    // The holes still say what was typed.
    s.activate(last(&s));
    assert_eq!(
        row(&s, "f_hole_diameter"),
        crate::command::FieldValue::Length(5.5)
    );
    assert_eq!(s.field_text("f_hole_play_sum"), "5.5 + 0.3 = 5.8 mm");
    s.cancel();
    near(part_volume(&reopen(&s)), 18000.0 - taken(5.8));
}

#[test]
fn a_thread_of_the_part_is_typed_once_and_chosen_by_name() {
    let mut s = Session::new();
    block(&mut s, 60.0, 30.0, 20.0);
    run(&mut s, "hole_list");
    s.set_field_text("f_hl_own", "Camera; 6.35; 1.27; 5.1; 55\nLoose; 8");
    assert!(try_ok(&mut s).is_err(), "the pitch is missing");
    s.set_field_text("f_hl_own", "Camera; 6.35; 1.27; 5.1; 55");
    ok(&mut s, "the table");
    let made = hole(&mut s, v3(30.0, 15.0, 20.0), |s| {
        flag(s, "f_hole_threaded", true);
        choose(s, "f_thread_standard", "ts_custom");
        choose(s, "f_thread_own", "Camera");
    });
    let Some(FeatureKind::Hole(h)) = s.cx.doc.feature(made).map(|f| f.kind.clone()) else {
        panic!("no hole");
    };
    assert_eq!(h.thread.standard, ThreadStandard::Custom);
    assert_eq!(
        (h.diameter, h.thread.diameter, h.thread.pitch),
        (5.1, 6.35, 1.27)
    );
    let rows = listed(&mut s);
    assert!(rows[0][4].starts_with("Camera x "), "{rows:?}");
}

#[test]
fn one_thread_on_several_holes_counts_at_each() {
    let mut s = Session::new();
    block(&mut s, 90.0, 30.0, 10.0);
    sketch_on(&mut s, "xy plane");
    for x in [15.0, 45.0, 75.0] {
        circle(&mut s, v2(x, 15.0), 2.5);
    }
    let sk = exit(&mut s);
    start_on(&mut s, "pocket", sk);
    flag(&mut s, "f_reversed", true);
    choose(&mut s, "f_type", "lt_up_to_last");
    ok(&mut s, "three bores");
    let before = part_volume(&s);
    s.click_empty();
    run(&mut s, "thread_tap");
    click_face(&mut s, v3(12.5, 15.0, 5.0), false);
    activate_box(&mut s, "f_thread_tap_limit");
    click_face(&mut s, v3(30.0, 5.0, 10.0), false);
    activate_box(&mut s, "f_thread_tap_more");
    click_face(&mut s, v3(42.5, 15.0, 5.0), false);
    click_face(&mut s, v3(72.5, 15.0, 5.0), false);
    choose(&mut s, "f_thread_standard", "ts_metric_coarse");
    choose(&mut s, "f_thread_tap_bottom", "thread_bottom_support_depth");
    ok(&mut s, "one thread, three holes");
    let thread = last(&s);
    let own = s.cx.build.threads.iter().filter(|t| t.0 == thread);
    assert_eq!(own.count(), 3);
    near(part_volume(&s), before);
    let rows = listed(&mut s);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0][0], "3");
    assert!(rows[0][4].starts_with("M6"), "{rows:?}");
}

#[test]
fn a_round_in_the_corner_of_a_pocket_is_no_hole() {
    let mut s = Session::new();
    block(&mut s, 60.0, 40.0, 20.0);
    let top = sketch_on_face(&mut s, v3(5.0, 5.0, 20.0));
    let _ = top;
    let (a, b) = (at(&s, v3(20.0, 10.0, 20.0)), at(&s, v3(40.0, 30.0, 20.0)));
    rectangle(&mut s, a, b);
    let sk = exit(&mut s);
    pocket(&mut s, sk, 10.0);
    let edges = [(20.0, 10.0), (40.0, 10.0), (40.0, 30.0), (20.0, 30.0)];
    let edges = edges.map(|(x, y)| v3(x, y, 15.0));
    fillet(&mut s, &edges, 4.0).unwrap();
    assert!(listed(&mut s).is_empty());
}
