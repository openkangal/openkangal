// SPDX-License-Identifier: AGPL-3.0-or-later
//! The options of Hole (docs/design/part-options.md §3): screw sizes, a hole
//! at every point of the positioning sketch, inch threads and hands, and
//! holes drilled again by a pattern that keeps specifications.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind, Hole, ThreadStandard};
use crate::parts::*;
use crate::session::Session;
use std::f64::consts::PI;

fn part_volume(s: &Session) -> f64 {
    let body = id(s, "PartBody");
    assert_valid(s, body);
    volume(s, body)
}

fn near(got: f64, expected: f64) {
    assert!(rel_close(got, expected, 1e-6), "{got} vs {expected}");
}

/// The entry a list row shows.
fn chosen(s: &Session, key: &str) -> &'static str {
    match row(s, key) {
        FieldValue::Choice { options, selected } => options[selected],
        value => panic!("{key} is no list: {value:?}"),
    }
}

/// A cover plate of 100 x 60 x 12 mm.
fn cover(s: &mut Session) -> f64 {
    sketch_on(s, "xy plane");
    rectangle(s, v2(0.0, 0.0), v2(100.0, 60.0));
    let sk = exit(s);
    pad(s, sk, 12.0);
    part_volume(s)
}

fn data(s: &Session, id: FeatureId) -> Hole {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Hole(h) => h.clone(),
        k => panic!("not a hole: {k:?}"),
    }
}

#[test]
fn a_cover_gets_all_its_counterbored_screw_holes_from_one_hole() {
    let mut s = Session::new();
    let plate = cover(&mut s);
    let made = hole(&mut s, v3(15.0, 15.0, 12.0), |s| {
        choose(s, "f_hole_type", "ht_counterbored");
        choose(s, "f_hole_screw", "M6");
        choose(s, "f_hole_extension", "lt_up_to_last");
        assert_eq!(row(s, "f_hole_head_diameter"), FieldValue::Length(11.0));
    });
    let one = PI * (3.3 * 3.3 * 12.0 + (5.5 * 5.5 - 3.3 * 3.3) * 6.4);
    near(part_volume(&s), plate - one);
    // Three more points in the positioning sketch; the hole takes them all.
    s.activate(made);
    s.press("f_hole_sketch");
    for p in [
        v3(85.0, 15.0, 12.0),
        v3(85.0, 45.0, 12.0),
        v3(15.0, 45.0, 12.0),
    ] {
        let at = at(&s, p);
        point(&mut s, at);
    }
    exit(&mut s);
    assert_eq!(s.active_id(), Some("hole"));
    flag(&mut s, "f_hole_all_points", true);
    ok(&mut s, "hole at every point");
    near(part_volume(&s), plate - 4.0 * one);
    near(part_volume(&reopen(&s)), plate - 4.0 * one);
    // The size is still M6 when the hole is edited; a loose fit widens it.
    s.activate(made);
    assert!(s.more_open());
    choose(&mut s, "f_hole_fit", "fit_loose");
    assert_eq!(row(&s, "f_hole_diameter"), FieldValue::Length(7.0));
    // A typed value is no screw's any more.
    length(&mut s, "f_hole_diameter", 7.2);
    assert!(!has_row(&s, "f_hole_fit"));
    s.cancel();
}

#[test]
fn a_new_hole_does_not_take_over_the_points_of_the_last_one() {
    let mut s = Session::new();
    cover(&mut s);
    hole(&mut s, v3(20.0, 20.0, 12.0), |s| {
        flag(s, "f_hole_all_points", true);
    });
    let next = hole(&mut s, v3(60.0, 20.0, 12.0), |_| {});
    assert!(!data(&s, next).all_points);
}

#[test]
fn a_hole_takes_an_inch_thread_and_a_left_hand() {
    let mut s = Session::new();
    cover(&mut s);
    let made = hole(&mut s, v3(50.0, 30.0, 12.0), |s| {
        flag(s, "f_hole_threaded", true);
        choose(s, "f_thread_standard", "ts_unified_coarse");
        flag(s, "f_thread_left", true);
        assert!(!has_row(s, "f_hole_screw"));
    });
    let h = data(&s, made);
    assert_eq!(h.thread.standard, ThreadStandard::UnifiedCoarse);
    assert!(h.thread.left_handed);
    assert!(h.thread.diameter > h.diameter);
    let back = reopen(&s);
    assert_eq!(data(&back, made).thread, h.thread);
}

#[test]
fn kept_specifications_drill_each_hole_to_its_own_depth() {
    let mut s = Session::new();
    // A step: 10 mm thick to x = 40, 20 mm beyond.
    sketch_on(&mut s, "zx plane");
    let pts = [
        v3(0.0, 0.0, 0.0),
        v3(80.0, 0.0, 0.0),
        v3(80.0, 0.0, 20.0),
        v3(40.0, 0.0, 20.0),
        v3(40.0, 0.0, 10.0),
        v3(0.0, 0.0, 10.0),
    ]
    .map(|p| at(&s, p));
    polygon(&mut s, &pts);
    let sk = exit(&mut s);
    pad(&mut s, sk, 30.0);
    let before = part_volume(&s);
    let (lo, hi) = bbox(solid(&s, id(&s, "PartBody")));
    let mid = (lo.y + hi.y) / 2.0;
    // From below, through the thin side.
    let drilled = hole(&mut s, v3(20.0, mid, 0.0), |s| {
        length(s, "f_hole_diameter", 6.0);
        choose(s, "f_hole_extension", "lt_up_to_last");
    });
    near(part_volume(&s), before - PI * 9.0 * 10.0);
    s.click_empty();
    s.click(drilled, false);
    run(&mut s, "rect_pattern");
    choose(&mut s, "f_pat_mode1", "pat_mode_instances_spacing");
    integer(&mut s, "f_pat_instances1", 2);
    length(&mut s, "f_pat_spacing1", 40.0);
    activate_box(&mut s, "f_pat_reference1");
    click_edge(&mut s, v3(30.0, lo.y, 0.0), false);
    flag(&mut s, "f_pat_keep_specs", true);
    if try_ok(&mut s).is_err() || part_volume(&s) > before - PI * 9.0 * 11.0 {
        // The edge runs the other way.
        let pattern = last(&s);
        if s.active_id().is_none() {
            s.activate(pattern);
        }
        flag(&mut s, "f_pat_reversed1", true);
        ok(&mut s, "pattern");
    }
    near(part_volume(&s), before - PI * 9.0 * 30.0);
}

/// 21 mm is the close hole of M20 and the loose one of M18: the one chosen is
/// shown again when the part is opened.
#[test]
fn a_hole_shows_the_size_it_was_given_after_reopening() {
    let mut s = Session::new();
    cover(&mut s);
    let made = hole(&mut s, v3(50.0, 30.0, 12.0), |s| {
        choose(s, "f_hole_screw", "M18");
        choose(s, "f_hole_fit", "fit_loose");
    });
    assert_eq!(data(&s, made).diameter, 21.0);
    let mut back = reopen(&s);
    back.activate(made);
    assert_eq!(chosen(&back, "f_hole_screw"), "M18");
    assert_eq!(chosen(&back, "f_hole_fit"), "fit_loose");
    back.cancel();
}

/// Points first, then Hole: the habit of many people.
#[test]
fn a_selected_sketch_of_points_or_circles_gets_a_hole_at_each() {
    let one = PI * 2.0 * 2.0 * 5.0;
    let set = |s: &mut Session| {
        length(s, "f_hole_diameter", 4.0);
        length(s, "f_hole_depth", 5.0);
        choose(s, "f_hole_bottom", "hb_flat");
    };
    for circles in [false, true] {
        let mut s = Session::new();
        let plate = cover(&mut s);
        let sketch = sketch_on_face(&mut s, v3(50.0, 30.0, 12.0));
        for p in [
            v3(20.0, 20.0, 12.0),
            v3(50.0, 40.0, 12.0),
            v3(80.0, 20.0, 12.0),
        ] {
            let at = at(&s, p);
            match circles {
                true => circle(&mut s, at, 1.0),
                false => point(&mut s, at),
            };
        }
        exit(&mut s);
        // Finish Sketch leaves it selected.
        run(&mut s, "hole");
        set(&mut s);
        ok(&mut s, "hole");
        let made = last(&s);
        assert_eq!(data(&s, made).sketch, sketch, "used, not copied");
        near(part_volume(&s), plate - 3.0 * one);
        near(part_volume(&reopen(&s)), plate - 3.0 * one);
        // A face picked after the sketch: one hole with a sketch of its own.
        s.click_empty();
        run(&mut s, "hole");
        s.click(sketch, false);
        click_face(&mut s, v3(10.0, 50.0, 12.0), false);
        set(&mut s);
        ok(&mut s, "a hole by a click");
        let other = data(&s, last(&s));
        assert!(!other.all_points && other.sketch != sketch);
        near(part_volume(&s), plate - 4.0 * one);
    }
}
