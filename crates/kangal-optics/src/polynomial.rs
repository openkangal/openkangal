// SPDX-License-Identifier: AGPL-3.0-or-later
//! A smooth function over a round face, as a polynomial in x and y: how a
//! warmed or bent surface differs from its design, a wavefront over a pupil.

use crate::least::fit;

/// Σ c·(x/r)^i·(y/r)^j with i + j up to its degree.
#[derive(Clone, Debug, PartialEq)]
pub struct Bend {
    /// The radius of the face; the terms count in parts of it.
    radius: f64,
    degree: usize,
    /// By rising i + j, within it by falling i.
    terms: Vec<f64>,
}

fn count(degree: usize) -> usize {
    (degree + 1) * (degree + 2) / 2
}

/// The powers of a value from 0 to `degree`.
fn powers(v: f64, degree: usize) -> Vec<f64> {
    let mut out = Vec::with_capacity(degree + 1);
    let mut p = 1.0;
    for _ in 0..=degree {
        out.push(p);
        p *= v;
    }
    out
}

/// The exponents of the terms, in their order.
fn exponents(degree: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..=degree).flat_map(|n| (0..=n).map(move |j| (n - j, j)))
}

impl Bend {
    /// Exactly `terms`, whose number must be that of a degree.
    pub fn new(radius: f64, terms: Vec<f64>) -> Option<Bend> {
        let degree = (0..=30).find(|d| count(*d) == terms.len())?;
        let sound = radius.is_finite() && radius > 0.0;
        sound.then_some(Bend {
            radius,
            degree,
            terms,
        })
    }

    /// The one of `degree` nearest to the values `(x, y, value)`; a lower
    /// degree when there are too few of them. `None` when even a plane is
    /// not decided.
    pub fn through(radius: f64, degree: usize, values: &[[f64; 3]]) -> Option<Bend> {
        let wanted: Vec<f64> = values.iter().map(|v| v[2]).collect();
        (1..=degree).rev().find_map(|degree| {
            // More places than terms, or it swings between them.
            if values.len() < count(degree) * 3 / 2 {
                return None;
            }
            let row = |v: &[f64; 3]| {
                let (x, y) = (powers(v[0] / radius, degree), powers(v[1] / radius, degree));
                exponents(degree).map(|(i, j)| x[i] * y[j]).collect()
            };
            let rows: Vec<Vec<f64>> = values.iter().map(row).collect();
            Bend::new(radius, fit(&rows, &wanted)?)
        })
    }

    pub fn at(&self, x: f64, y: f64) -> f64 {
        self.value_and_slope(x, y).0
    }

    /// The value, and how it rises along x and y.
    pub fn value_and_slope(&self, x: f64, y: f64) -> (f64, [f64; 2]) {
        let (px, py) = (
            powers(x / self.radius, self.degree),
            powers(y / self.radius, self.degree),
        );
        let (mut v, mut dx, mut dy) = (0.0, 0.0, 0.0);
        for ((i, j), c) in exponents(self.degree).zip(&self.terms) {
            v += c * px[i] * py[j];
            if i > 0 {
                dx += c * i as f64 * px[i - 1] * py[j];
            }
            if j > 0 {
                dy += c * j as f64 * px[i] * py[j - 1];
            }
        }
        (v, [dx / self.radius, dy / self.radius])
    }

    /// The same, `factor` times as high.
    pub fn times(&self, factor: f64) -> Bend {
        Bend {
            terms: self.terms.iter().map(|t| t * factor).collect(),
            ..self.clone()
        }
    }

    pub fn radius(&self) -> f64 {
        self.radius
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bend_goes_through_its_points_and_knows_its_slope() {
        let f = |x: f64, y: f64| 0.2 + 0.01 * x - 0.03 * x * y + 0.002 * y.powi(3);
        let mut points = Vec::new();
        for i in -5..=5 {
            for j in -5..=5 {
                let (x, y) = (f64::from(i), f64::from(j));
                points.push([x, y, f(x, y)]);
            }
        }
        let bend = Bend::through(5.0, 4, &points).unwrap();
        let (v, [dx, dy]) = bend.value_and_slope(1.3, -2.4);
        assert!((v - f(1.3, -2.4)).abs() < 1e-12);
        assert!((dx - (0.01 + 0.03 * 2.4)).abs() < 1e-12);
        assert!((dy - (-0.03 * 1.3 + 0.006 * 2.4 * 2.4)).abs() < 1e-12);
        assert!((bend.times(2.0).at(1.0, 1.0) - 2.0 * f(1.0, 1.0)).abs() < 1e-12);
    }

    #[test]
    fn few_points_give_a_lower_degree() {
        let points = [
            [1.0, 0.0, 1.0],
            [-1.0, 0.0, -1.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.5, 0.5, 0.5],
        ];
        let bend = Bend::through(1.0, 6, &points).unwrap();
        assert!((bend.at(0.3, 0.2) - 0.3).abs() < 1e-12);
        assert_eq!(Bend::through(1.0, 6, &points[..2]), None);
    }
}
