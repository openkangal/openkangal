// SPDX-License-Identifier: AGPL-3.0-or-later
use super::{collect, pieces, sum};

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
