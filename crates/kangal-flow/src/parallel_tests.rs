// SPDX-License-Identifier: AGPL-3.0-or-later
use super::{ask, collect, pieces, sum};

#[test]
fn every_number_is_reached_once() {
    for count in [0, 1, 4096, 4097, 100_000] {
        let all = collect(count, 100, |i| i + 1);
        assert!(all.iter().enumerate().all(|(i, v)| *v == i + 1), "{count}");
    }
    let mut firsts = vec![0; 100_000];
    pieces(&mut firsts, 1000, 100, |first, piece| piece.fill(first));
    assert!((firsts.iter().enumerate()).all(|(i, first)| *first == i / 1000 * 1000));
}

#[test]
fn a_sum_does_not_hang_on_the_work_it_is_said_to_be() {
    let of = |i: usize| 1.0 / (i as f64 + 0.3);
    assert_eq!(sum(300_000, 1, of), sum(300_000, 1000, of));
    assert_eq!(sum(0, 1, of), 0.0);
}

/// Values that take very different times come back in their places, also with a last piece
/// that is not full, and with none at all.
#[test]
fn what_is_asked_comes_back_in_order() {
    let of = |i: usize| (0..(i % 7) * 50).fold(i as f64, |v, k| v + (k as f64).sin());
    for count in [0, 1, 63, 64, 10_007] {
        let alone: Vec<f64> = (0..count).map(of).collect();
        assert_eq!(ask(count, 1_000_000, of), alone);
        assert_eq!(ask(count, 1, of), alone);
    }
}
