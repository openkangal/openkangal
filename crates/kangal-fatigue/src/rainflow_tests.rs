// SPDX-License-Identifier: AGPL-3.0-or-later
//! Counting against the worked example of ASTM E1049 and simple histories.

use crate::rainflow::{closed_loop, once, repeating, turning_points, without_small, Cycle};

/// The history of the example in ASTM E1049, section 5.4.4.
const EXAMPLE: [f64; 9] = [-2.0, 1.0, -3.0, 5.0, -1.0, 3.0, -4.0, 4.0, -2.0];

/// Range and number of the cycles, by range.
fn table(cycles: &[Cycle]) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for c in cycles {
        match out.iter_mut().find(|r| r.0 == c.range()) {
            Some(r) => r.1 += c.count,
            None => out.push((c.range(), c.count)),
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

#[test]
fn a_single_run_gives_the_published_table() {
    let want = vec![(3.0, 0.5), (4.0, 1.5), (6.0, 0.5), (8.0, 1.0), (9.0, 0.5)];
    assert_eq!(table(&once(&EXAMPLE)), want);
}

/// Repeated, the example closes cycles of 9, 7, 4 and 3: the simplified
/// count of the standard, which starts at the highest peak.
#[test]
fn a_repeated_run_closes_every_cycle() {
    let want = vec![(3.0, 1.0), (4.0, 1.0), (7.0, 1.0), (9.0, 1.0)];
    assert_eq!(table(&repeating(&EXAMPLE)), want);
}

#[test]
fn the_start_of_a_repeated_history_does_not_matter() {
    let want = table(&repeating(&EXAMPLE));
    // The last value and the first are the same: eight steps in the round.
    for start in 0..8 {
        let mut turned = EXAMPLE[..8].to_vec();
        turned.rotate_left(start);
        assert_eq!(table(&repeating(&turned)), want, "started at {start}");
    }
}

#[test]
fn turning_points_leave_out_what_lies_between() {
    let v = [0.0, 1.0, 1.0, 2.0, 1.5, 1.5, 0.0, 3.0];
    assert_eq!(turning_points(&v), [0, 3, 6, 7]);
    assert_eq!(turning_points(&[4.0; 5]), [0]);
}

#[test]
fn a_constant_or_empty_history_has_no_cycles() {
    for v in [&[][..], &[7.0], &[7.0, 7.0, 7.0]] {
        assert!(closed_loop(v).is_empty());
        assert!(repeating(v).is_empty() && once(v).is_empty());
    }
}

#[test]
fn two_steps_are_one_cycle() {
    let one = Cycle::between(0.0, 100.0, 1.0);
    assert_eq!(repeating(&[0.0, 100.0]), [one]);
    assert_eq!(repeating(&[100.0, 0.0, 100.0]), [one]);
    assert_eq!(
        (one.amplitude(), one.mean(), one.ratio()),
        (50.0, 50.0, Some(0.0))
    );
}

/// Turns of less than the band go; what is left keeps its ends exactly.
#[test]
fn small_swings_are_left_out_of_a_history() {
    let noisy = [0.0, 3.0, 2.5, 10.0, 9.6, 9.9, -4.0, -3.5, -5.0, 0.4];
    assert_eq!(without_small(&noisy, 1.0), [10.0, -5.0, 10.0]);
    // 3 to 2.5 and back is a turn of its own with a finer band.
    let finer = without_small(&noisy, 0.45);
    assert_eq!(finer, [10.0, -4.0, -3.5, -5.0, 3.0, 2.5, 10.0]);
    assert_eq!(without_small(&noisy, 0.0), closed_loop(&noisy));
    assert!(without_small(&[2.0, 2.0], 1.0).is_empty());
}
