// SPDX-License-Identifier: AGPL-3.0-or-later
//! A smooth change of a curve through given points that leaves its ends
//! where they are (docs/design/bladed-wheel.md, "Shaping by hand").
//!
//! It is the sum of bells `exp(-d²/2w²)` around the points and the ends,
//! weighted so that every condition holds: free of corners at any order, as
//! the faces laid out along a blade need it, and without the swings of a
//! polynomial through the same points.

/// Width of a bell as a part of the way.
const WIDTH: f64 = 0.28;
/// How near a point may come to an end or to the next point.
pub const APART: f64 = 0.05;
/// The most points between the ends.
pub const MOST: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Condition {
    Value(f64),
    Slope(f64),
}

/// The change along the way from 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    terms: Vec<(Condition, f64)>,
}

/// Whether the ways of `points` rise and leave room.
pub fn in_order(points: &[[f64; 2]]) -> bool {
    // A hair of room for a way that was typed.
    let room = APART - 1e-9;
    let mut last = 0.0;
    for [way, by] in points {
        if !by.is_finite() || !way.is_finite() || way - last < room {
            return false;
        }
        last = *way;
    }
    points.len() <= MOST && 1.0 - last >= room
}

impl Change {
    /// Through the points `[way, change]` and 0 at both ends; `flat`: the
    /// ends keep their direction as well. `None` without points in order.
    pub fn through(points: &[[f64; 2]], flat: bool) -> Option<Change> {
        if points.is_empty() || !in_order(points) {
            return None;
        }
        let mut wanted = vec![(Condition::Value(0.0), 0.0), (Condition::Value(1.0), 0.0)];
        if flat {
            wanted.extend([(Condition::Slope(0.0), 0.0), (Condition::Slope(1.0), 0.0)]);
        }
        wanted.extend(points.iter().map(|&[way, by]| (Condition::Value(way), by)));
        let rows = wanted.iter().map(|&(a, value)| {
            let mut row: Vec<f64> = wanted.iter().map(|&(b, _)| between(a, b)).collect();
            row.push(value);
            row
        });
        let weights = solved(rows.collect())?;
        let terms = wanted.into_iter().map(|(at, _)| at).zip(weights);
        Some(Change {
            terms: terms.collect(),
        })
    }

    pub fn at(&self, way: f64) -> f64 {
        let part = |&(at, weight): &(Condition, f64)| weight * between(Condition::Value(way), at);
        self.terms.iter().map(part).sum()
    }
}

/// What the bell of `b` gives to the condition `a`.
fn between(a: Condition, b: Condition) -> f64 {
    use Condition::{Slope, Value};
    let bell = |d: f64| (-0.5 * (d / WIDTH).powi(2)).exp();
    let square = WIDTH * WIDTH;
    match (a, b) {
        (Value(x), Value(y)) => bell(x - y),
        (Value(x), Slope(y)) => (x - y) / square * bell(x - y),
        (Slope(x), Value(y)) => (y - x) / square * bell(x - y),
        (Slope(x), Slope(y)) => (1.0 - (x - y).powi(2) / square) / square * bell(x - y),
    }
}

/// Solves the rows `coefficients | value` by elimination.
fn solved(mut rows: Vec<Vec<f64>>) -> Option<Vec<f64>> {
    let n = rows.len();
    for k in 0..n {
        let lead = (k..n).max_by(|&a, &b| rows[a][k].abs().total_cmp(&rows[b][k].abs()))?;
        rows.swap(k, lead);
        let pivot = rows[k].clone();
        if pivot[k].abs() < 1e-13 {
            return None;
        }
        for row in rows.iter_mut().skip(k + 1) {
            let f = row[k] / pivot[k];
            row.iter_mut().zip(&pivot).for_each(|(v, p)| *v -= f * p);
        }
    }
    let mut out = vec![0.0; n];
    for k in (0..n).rev() {
        let known: f64 = (k + 1..n).map(|j| rows[k][j] * out[j]).sum();
        out[k] = (rows[k][n] - known) / rows[k][k];
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_goes_through_its_points_and_leaves_the_ends() {
        let sets: [&[[f64; 2]]; 4] = [
            &[[0.5, 1.0]],
            &[[0.05, 1.0]],
            &[[0.2, 1.0], [0.4, 0.5], [0.8, -1.0]],
            &[[0.1, 1.0], [0.3, 0.8], [0.5, 1.0], [0.7, 0.8], [0.9, 1.0]],
        ];
        for points in sets {
            for flat in [false, true] {
                let c = Change::through(points, flat).unwrap();
                for &[way, by] in points {
                    assert!((c.at(way) - by).abs() < 1e-7, "{way}: {}", c.at(way));
                }
                assert!(c.at(0.0).abs() < 1e-7 && c.at(1.0).abs() < 1e-7);
                let slope = |x: f64| (c.at(x + 1e-5) - c.at(x - 1e-5)) / 2e-5;
                if flat {
                    assert!(slope(0.0).abs() < 1e-3 && slope(1.0).abs() < 1e-3);
                }
                let most = (0..=100).map(|k| c.at(f64::from(k) / 100.0).abs());
                let most = most.fold(0.0, f64::max);
                println!("{points:?} flat {flat}: at most {most:.2}");
            }
        }
        // One point in the middle is the highest place.
        let c = Change::through(&[[0.5, 1.0]], true).unwrap();
        assert!((0..=50).all(|k| c.at(f64::from(k) / 50.0) < 1.0 + 1e-9));
    }

    #[test]
    fn points_out_of_order_make_none() {
        for points in [
            &[][..],
            &[[0.02, 1.0]],
            &[[0.97, 1.0]],
            &[[0.5, 1.0], [0.4, 1.0]],
            &[[0.5, 1.0], [0.52, 1.0]],
            &[[0.5, f64::NAN]],
        ] {
            assert!(Change::through(points, false).is_none(), "{points:?}");
        }
    }
}
