// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first points: spread so that every variable takes all parts of its
//! range (a Latin hypercube, McKay, Beckman and Conover 1979), the best of
//! several such by the distance of its nearest two points.

use crate::place::distance2;
use crate::random::Random;

/// Arrangements looked at.
const TRIES: usize = 200;

/// `count` points in `dims` variables from 0 to 1, spread around the points
/// `known`.
pub(crate) fn spread(
    count: usize,
    dims: usize,
    known: &[Vec<f64>],
    random: &mut Random,
) -> Vec<Vec<f64>> {
    let mut best = (f64::NEG_INFINITY, Vec::new());
    for _ in 0..TRIES {
        let points = latin(count, dims, random);
        let mut least = f64::INFINITY;
        for (n, p) in points.iter().enumerate() {
            for q in points[..n].iter().chain(known) {
                least = least.min(distance2(p, q));
            }
        }
        if least > best.0 {
            best = (least, points);
        }
    }
    best.1
}

/// One arrangement by chance.
pub(crate) fn latin(count: usize, dims: usize, random: &mut Random) -> Vec<Vec<f64>> {
    let mut points = vec![vec![0.0; dims]; count];
    for d in 0..dims {
        let mut order: Vec<usize> = (0..count).collect();
        for n in (1..count).rev() {
            order.swap(n, random.below(n + 1));
        }
        for (p, o) in points.iter_mut().zip(order) {
            p[d] = (o as f64 + 0.5) / count as f64;
        }
    }
    points
}
