// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shaft and Groove with an open profile the material closes
//! (docs/design/revolve.md §5), on a turned bar, against closed forms.

use crate::command::FieldValue;
use crate::doc::FeatureKind;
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

/// A bar of radius 20 about the z axis, from z = 0 to 100.
fn bar(s: &mut Session) -> f64 {
    sketch_on(s, "xy plane");
    circle(s, v2(0.0, 0.0), 20.0);
    let sk = exit(s);
    pad(s, sk, 100.0);
    PI * 400.0 * 100.0
}

/// A sketch on the zx plane of the lines through `points` (x, z), with the
/// z axis; selected.
fn chain(s: &mut Session, points: &[(f64, f64)]) {
    sketch_on(s, "zx plane");
    let place = |s: &Session, x: f64, z: f64| at(s, v3(x, 0.0, z));
    let points: Vec<_> = points.iter().map(|&(x, z)| place(s, x, z)).collect();
    lines(s, &points);
    let (a, b) = (place(s, 0.0, -10.0), place(s, 0.0, 120.0));
    axis(s, a, b);
    let sk = exit(s);
    s.click_empty();
    s.click(sk, false);
}

#[test]
fn one_line_turns_a_bar_down_or_bores_it() {
    let mut s = Session::new();
    let whole = bar(&mut s);
    chain(&mut s, &[(15.0, 30.0), (15.0, 60.0)]);
    run(&mut s, "groove");
    assert_eq!(row(&s, "f_reverse_side"), FieldValue::Bool(false));
    // Toward the axis: the core goes, the ends carried on out of the bar.
    ok(&mut s, "a bore by one line");
    let made = last(&s);
    near(part_volume(&s), whole - PI * 225.0 * 100.0);
    // The other side: the bar turned down to 15.
    s.activate(made);
    flag(&mut s, "f_reverse_side", true);
    ok(&mut s, "a bar turned down");
    near(part_volume(&s), PI * 225.0 * 100.0);
    // A half turn takes half of it.
    s.activate(made);
    angle(&mut s, "f_first_angle", 180.0);
    ok(&mut s, "half of it");
    near(part_volume(&s), PI * (225.0 + 400.0) / 2.0 * 100.0);
    let back = reopen(&s);
    near(part_volume(&back), PI * (225.0 + 400.0) / 2.0 * 100.0);
    let FeatureKind::Groove(rev) = &back.cx.doc.feature(made).unwrap().kind else {
        panic!("no groove");
    };
    assert!(rev.reverse_side);
}

#[test]
fn a_facing_cut_takes_either_end() {
    let mut s = Session::new();
    let whole = bar(&mut s);
    // From the axis outward at z = 70; the axis starts below.
    chain(&mut s, &[(0.0, 70.0), (12.0, 70.0)]);
    run(&mut s, "groove");
    ok(&mut s, "the lower part gone");
    let made = last(&s);
    near(part_volume(&s), whole * 0.3);
    s.activate(made);
    flag(&mut s, "f_reverse_side", true);
    ok(&mut s, "the upper part gone");
    near(part_volume(&s), whole * 0.7);
}

#[test]
fn the_outside_of_a_chain_on_the_axis_leaves_what_it_encloses() {
    let mut s = Session::new();
    bar(&mut s);
    // A stub of radius 8 from z = 40 to 90, cut out of the bar.
    let points = [(0.0, 40.0), (8.0, 40.0), (8.0, 90.0), (0.0, 90.0)];
    chain(&mut s, &points);
    run(&mut s, "groove");
    flag(&mut s, "f_reverse_side", true);
    ok(&mut s, "only the stub stays");
    near(part_volume(&s), PI * 64.0 * 50.0);
}

#[test]
fn a_collar_stands_on_the_bar_its_open_ends_lie_on() {
    let mut s = Session::new();
    let whole = bar(&mut s);
    let points = [(20.0, 40.0), (30.0, 40.0), (30.0, 50.0), (20.0, 50.0)];
    chain(&mut s, &points);
    run(&mut s, "shaft");
    assert!(!has_row(&s, "f_reverse_side"));
    ok(&mut s, "a collar");
    near(part_volume(&s), whole + PI * (900.0 - 400.0) * 10.0);
}
