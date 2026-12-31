// SPDX-License-Identifier: AGPL-3.0-or-later
//! A smooth surface through values at points: hills `(1 - r)^4 (4 r + 1)` about
//! each of them that end at a reach, and a part that changes evenly.

use super::dense::{own_directions, solve};
use crate::vec3::{dot, norm, sub, V3};

/// Directions in which the points spread less than this part of the largest
/// do not count: they lie in a plane or on a line.
const FLAT: f64 = 1e-8;

#[derive(Clone, Debug)]
pub(super) struct Smooth {
    reach: f64,
    /// Of the hill about each point.
    hills: Vec<f64>,
    /// The even part: its value at the middle and its slope along the
    /// directions the points spread in.
    level: f64,
    middle: V3,
    slopes: Vec<(V3, f64)>,
}

fn hill(r: f64) -> f64 {
    match r < 1.0 {
        true => (1.0 - r).powi(4) * (4.0 * r + 1.0),
        false => 0.0,
    }
}

/// The middle of `points`, how far they spread and the directions they spread
/// in, the farthest first.
pub(super) fn spread(points: &[V3]) -> (V3, f64, Vec<V3>) {
    let count = points.len() as f64;
    let middle = [0, 1, 2].map(|k| points.iter().map(|p| p[k]).sum::<f64>() / count);
    let mut sum = [[0.0; 3]; 3];
    for p in points {
        let d = sub(*p, middle);
        for (row, x) in sum.iter_mut().zip(d) {
            for (v, y) in row.iter_mut().zip(d) {
                *v += x * y;
            }
        }
    }
    let own = own_directions(sum);
    let largest = own[0].0;
    // The own values are squares; rounding leaves some 1e-16 of the largest.
    let least = (FLAT * FLAT).max(1e-14) * largest;
    let kept = own.iter().filter(|o| o.0 > least);
    let size = (largest / count).max(0.0).sqrt();
    (middle, size, kept.map(|o| o.1).collect())
}

impl Smooth {
    pub fn new(points: &[V3], values: &[f64], reach: f64) -> Option<Smooth> {
        let (middle, size, directions) = spread(points);
        let (count, even) = (points.len(), 1 + directions.len());
        let n = count + even;
        let mut a = vec![0.0; n * n];
        for (i, p) in points.iter().enumerate() {
            for (j, q) in points.iter().enumerate() {
                a[i * n + j] = hill(norm(sub(*p, *q)) / reach);
            }
            let along = directions.iter().map(|d| dot(sub(*p, middle), *d) / size);
            for (k, v) in std::iter::once(1.0).chain(along).enumerate() {
                a[i * n + count + k] = v;
                a[(count + k) * n + i] = v;
            }
        }
        let mut b = values.to_vec();
        b.resize(n, 0.0);
        let mut hills = solve(a, b)?;
        let own = hills.split_off(count);
        let slopes = directions.into_iter().zip(&own[1..]);
        Some(Smooth {
            reach,
            hills,
            level: own[0],
            middle,
            slopes: slopes.map(|(d, v)| (d, v / size)).collect(),
        })
    }

    pub fn at(&self, p: V3, points: &[V3]) -> f64 {
        let hills = points.iter().zip(&self.hills);
        let hills: f64 = hills
            .map(|(q, g)| g * hill(norm(sub(p, *q)) / self.reach))
            .sum();
        let d = sub(p, self.middle);
        let even = self.slopes.iter().map(|(along, v)| v * dot(d, *along));
        self.level + even.sum::<f64>() + hills
    }
}
