// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much shakings know of each other: the cross densities of the
//! excitations of a random vibration, `G_kl = y_kl sqrt(G_k G_l)`.
//!
//! A wave that runs along the ground comes to one support after the other and
//! loses its likeness on the way:
//! `y_kl = exp(-(a w d / v_s)²) exp(-i w d_L / v_a)`, with `d` the distance of
//! the two and `d_L` that along the wave (K. Konakli and A. Der Kiureghian,
//! 15th World Conference on Earthquake Engineering, 2012).

use crate::{Complex, ResponseError};

/// How much the excitations know of each other.
#[derive(Clone, Debug, PartialEq)]
pub enum Likeness {
    /// Between every two of them the same part, in phase. 0: they know
    /// nothing of each other; 1: they are one shaking.
    Even(f64),
    Wave(Wave),
}

/// A shaking that runs along the ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    /// Where each excitation stands.
    pub places: Vec<[f64; 3]>,
    /// The way it runs, of any length.
    pub way: [f64; 3],
    /// How fast it is seen to run along the way, in lengths of the places per
    /// second; negative: against it.
    pub speed: f64,
    /// How much likeness is lost over a distance: `a / v_s`, seconds per
    /// length. 0: none, as of wheels that run over the same road one behind
    /// the other.
    pub loss: f64,
}

/// What is left of a pivot below this is rounding.
const NOTHING: f64 = 1e-10;

impl Likeness {
    pub(crate) fn check(&self, excitations: usize) -> Result<(), ResponseError> {
        match self {
            Likeness::Even(link) if (0.0..=1.0).contains(link) => Ok(()),
            Likeness::Even(_) => Err(ResponseError::BadValue(
                "how much random loads know of each other: 0 to 1",
            )),
            Likeness::Wave(w) => {
                let finite = |v: &[f64; 3]| v.iter().all(|x| x.is_finite());
                let sound = w.places.len() == excitations
                    && w.places.iter().all(finite)
                    && finite(&w.way)
                    && length(w.way) > 0.0
                    && w.speed.is_finite()
                    && w.speed != 0.0
                    && w.loss >= 0.0
                    && w.loss.is_finite();
                match sound {
                    true => Ok(()),
                    false => Err(ResponseError::BadValue("the wave that shakes the supports")),
                }
            }
        }
    }

    /// `y_kl` at `omega`, rad/s.
    pub fn between(&self, k: usize, l: usize, omega: f64) -> Complex {
        if k == l {
            return Complex::ONE;
        }
        match self {
            Likeness::Even(link) => Complex::from(*link),
            Likeness::Wave(w) => {
                let away = [0, 1, 2].map(|i| w.places[k][i] - w.places[l][i]);
                let along: f64 = away.iter().zip(&w.way).map(|(a, b)| a * b).sum();
                let left = (-(w.loss * omega * length(away)).powi(2)).exp();
                Complex::turned(-omega * along / length(w.way) / w.speed) * left
            }
        }
    }

    /// Columns `c` with `y = sum(c c*)`: each is a shaking by itself, in which
    /// every excitation has its part.
    pub(crate) fn columns(
        &self,
        excitations: usize,
        omega: f64,
    ) -> Result<Vec<Vec<Complex>>, ResponseError> {
        let mut out: Vec<Vec<Complex>> = Vec::with_capacity(excitations);
        for p in 0..excitations {
            let left = |i: usize| {
                out.iter().fold(self.between(i, p, omega), |sum, c| {
                    sum - c[i] * c[p].conjugate()
                })
            };
            let pivot = left(p).re;
            if pivot < -NOTHING {
                return Err(ResponseError::BadValue(
                    "a likeness of the supports that no shaking can have",
                ));
            }
            if pivot <= NOTHING {
                continue;
            }
            let by = 1.0 / pivot.sqrt();
            let column = (0..excitations).map(|i| match i < p {
                true => Complex::ZERO,
                false => left(i) * by,
            });
            let column = column.collect();
            out.push(column);
        }
        Ok(out)
    }
}

fn length(v: [f64; 3]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_make_the_likeness_again() {
        let wave = Likeness::Wave(Wave {
            places: vec![[0.0; 3], [10.0, 0.0, 0.0], [10.0, 4.0, 0.0]],
            way: [2.0, 0.0, 0.0],
            speed: 100.0,
            loss: 0.2 / 60.0,
        });
        for y in [wave, Likeness::Even(0.4), Likeness::Even(1.0)] {
            y.check(3).unwrap();
            for omega in [0.1, 6.0, 80.0] {
                let columns = y.columns(3, omega).unwrap();
                for (k, l) in [(0, 0), (1, 0), (0, 2), (2, 1)] {
                    let sum = columns
                        .iter()
                        .fold(Complex::ZERO, |s, c| s + c[k] * c[l].conjugate());
                    let off = (sum - y.between(k, l, omega)).amplitude();
                    assert!(off < 1e-9, "{k} {l} at {omega}: {off}");
                }
            }
        }
        assert_eq!(Likeness::Even(1.0).columns(4, 1.0).unwrap().len(), 1);
    }
}
