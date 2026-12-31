// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bends worked out by hand (R 4, T 2, 90 degrees unless said).

use super::*;
use std::f64::consts::{FRAC_PI_2, PI};

const K: f64 = 0.400_514_998;

fn row(id: &str, radius: f64, angle: f64, way: Way, value: f64) -> BendRow {
    BendRow {
        id: id.into(),
        thickness: 2.0,
        radius,
        angle,
        way,
        value,
        ..BendRow::default()
    }
}

fn close(a: f64, b: f64, within: f64) {
    assert!((a - b).abs() <= within, "{a} vs {b}");
}

#[test]
fn a_bend_told_in_three_ways_is_one_bend() {
    let length = 7.541_440_282;
    let rows = [
        row("k", 4.0, 90.0, Way::Factor, K),
        row("ba", 4.0, 90.0, Way::Length, length),
        row("bd", 4.0, 90.0, Way::Deduction, 4.458_559_718),
    ];
    for r in &rows {
        close(r.factor().unwrap(), K, 1e-9);
        close(r.length().unwrap(), length, 5e-9);
        // Legs of 50 and 50.
        let s = set_back(2.0, 4.0, FRAC_PI_2, Legs::Sharp);
        close(
            100.0 - (2.0 * s - r.length().unwrap()),
            95.541_440_282,
            5e-9,
        );
    }
}

#[test]
fn beyond_a_right_angle_it_counts_where_the_legs_end() {
    let turn = 135_f64.to_radians();
    let length = allowance(2.0, 4.0, turn, K);
    let sharp = 2.0 * set_back(2.0, 4.0, turn, Legs::Sharp) - length;
    let outermost = 2.0 * set_back(2.0, 4.0, turn, Legs::Outermost) - length;
    close(sharp, 17.658, 1e-3);
    close(outermost, 0.688, 1e-3);
    let mut r = row("a", 4.0, 135.0, Way::Deduction, outermost);
    assert_eq!(r.factor(), Err(Flaw::Factor), "read as if to the corner");
    r.legs = Legs::Outermost;
    close(r.factor().unwrap(), K, 1e-9);
    r.angle = 180.0;
    r.legs = Legs::Sharp;
    assert_eq!(r.factor(), Err(Flaw::Legs));
}

#[test]
fn between_two_angles_the_factor_is_even_and_the_deduction_is_not() {
    let rows = [
        row("60", 4.0, 60.0, Way::Factor, 0.40),
        row("120", 4.0, 120.0, Way::Factor, 0.44),
    ];
    let found = factor(&rows, Between::Evenly, 2.0, 4.0, FRAC_PI_2).unwrap();
    close(found.k, 0.42, 1e-12);
    assert_eq!(found.rows, ["60", "120"]);
    let deduction = 12.0 - allowance(2.0, 4.0, FRAC_PI_2, found.k);
    close(deduction, 4.397_346, 1e-6);
    let refused = factor(&rows, Between::Refuse, 2.0, 4.0, FRAC_PI_2);
    assert_eq!(refused, Err(Missing::Between));
    let near = factor(&rows, Between::Nearest, 2.0, 4.0, 80_f64.to_radians()).unwrap();
    assert_eq!(near.rows, ["60"]);
}

#[test]
fn a_cell_of_four_rows_is_filled_evenly_and_never_left() {
    let rows = [
        row("a", 4.0, 60.0, Way::Factor, 0.36),
        row("b", 8.0, 60.0, Way::Factor, 0.38),
        row("c", 4.0, 90.0, Way::Factor, 0.42),
        row("d", 8.0, 90.0, Way::Factor, 0.45),
    ];
    let turn = 75_f64.to_radians();
    let at = |rows: &[BendRow], r: f64, a: f64| factor(rows, Between::Evenly, 2.0, r, a);
    let found = at(&rows, 5.0, turn).unwrap();
    // A quarter of the way over the radius: 0.365 at 60 degrees, 0.4275 at 90.
    close(found.k, 0.396_25, 1e-12);
    close(allowance(2.0, 5.0, turn, found.k), 7.582_365, 1e-6);
    // At a row the row itself.
    assert_eq!(at(&rows, 8.0, FRAC_PI_2).unwrap().rows, ["d"]);
    // Without one corner the cell is not filled.
    assert_eq!(at(&rows[..3], 5.0, turn), Err(Missing::Between));
    assert_eq!(at(&rows, 8.5, turn), Err(Missing::Beyond));
    assert_eq!(at(&rows, 5.0, PI), Err(Missing::Beyond));
    let thicker = factor(&rows, Between::Evenly, 2.1, 5.0, turn);
    assert_eq!(thicker, Err(Missing::Sheet));
}

#[test]
fn a_closed_hem_keeps_the_length_that_was_typed() {
    let rows = [row("hem", 0.0, 180.0, Way::Length, 0.86)];
    for radius in [1e-4, 0.01, 0.05] {
        let k = factor(&rows, Between::Evenly, 2.0, radius, PI).unwrap().k;
        close(allowance(2.0, radius, PI, k), 0.86, 1e-9);
    }
    let open = factor(&rows, Between::Evenly, 2.0, 1.0, PI);
    assert_eq!(open, Err(Missing::Beyond));
}

#[test]
fn a_factor_above_the_middle_is_taken_with_a_remark() {
    let high = row("a", 4.0, 90.0, Way::Factor, 0.55);
    assert_eq!(high.factor(), Ok(0.55));
    assert_eq!(high.remark(), Some(Remark::High));
    let far = row("a", 4.0, 90.0, Way::Factor, 0.61);
    assert_eq!(far.factor(), Err(Flaw::Factor));
    let small = row("a", 4.0, 20.0, Way::Factor, 0.4);
    assert_eq!(small.remark(), Some(Remark::Small));
    assert_eq!(BendRow::default().factor(), Err(Flaw::Size));
}

#[test]
fn a_trial_strip_gives_the_bend_and_how_sure_it_is() {
    let one = Strip {
        thickness: 2.0,
        radius: 4.0,
        angle: FRAC_PI_2,
        bends: 1,
        flat: 100.0,
        legs: 104.2,
        reading: 0.05,
    };
    let read = one.read().unwrap();
    close(read.length, 7.8, 1e-9);
    close(read.deduction, 4.2, 1e-9);
    close(read.factor, 0.482_817, 1e-6);
    close(read.open, 0.028, 5e-4);
    let four = Strip {
        bends: 4,
        legs: 116.8,
        ..one
    };
    close(four.read().unwrap().factor, read.factor, 1e-9);
    close(four.read().unwrap().open, 0.010, 5e-4);
    assert_eq!(Strip { angle: PI, ..one }.read(), None);
}
