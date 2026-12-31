// SPDX-License-Identifier: AGPL-3.0-or-later
//! Filters and couplers of pieces of line. All pieces are without loss and
//! without what their ends and steps add; `f` is the frequency over the one
//! they are made for.
//! After G. L. Matthaei, L. Young, E. M. T. Jones, Microwave Filters,
//! chapters 7 and 8 (S. B. Cohn, Proc. IRE 46 (1958) 186 for the coupled
//! pieces), and D. M. Pozar, Microwave Engineering, 4th ed., chapters 7 and 8.

use super::prototype;
use super::Response;
use crate::networks::{in_a_row, line, referred};
use crate::scatter::Scattering;
use crate::vector::{J, NOTHING, ONE};
use crate::Matrix;
use faer::c64;
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI, SQRT_2};

/// A piece of line and its angle, rad, at the edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub impedance: f64,
    pub angle: f64,
}

/// Wide pieces in the place of capacitors, narrow ones in that of coils.
#[derive(Clone, Debug, PartialEq)]
pub struct Stepped {
    pub pieces: Vec<Piece>,
    /// ohm.
    pub source: f64,
    pub load: f64,
}

impl Stepped {
    /// `low` and `high`: the impedances that can be made, ohm.
    pub fn of(
        response: Response,
        order: usize,
        source: f64,
        [low, high]: [f64; 2],
    ) -> Option<Stepped> {
        let good = low > 0.0 && low < source && source < high && high.is_finite();
        let g = prototype(response, order).filter(|_| good && response.takes(order))?;
        let piece = |i: usize| match i % 2 {
            0 => Piece {
                impedance: low,
                angle: g[i] * low / source,
            },
            _ => Piece {
                impedance: high,
                angle: g[i] * source / high,
            },
        };
        let last = g[order];
        Some(Stepped {
            pieces: (0..order).map(piece).collect(),
            source,
            load: match order % 2 {
                1 => source * last,
                _ => source / last,
            },
        })
    }

    /// A piece longer than an eighth of a wave is no coil and no capacitor any
    /// more.
    pub fn is_short(&self) -> bool {
        self.pieces.iter().all(|p| p.angle <= 0.25 * PI)
    }

    pub fn at(&self, f: f64) -> Option<Matrix> {
        let r = self.source;
        let mut all = line(r, 0.0, r);
        for p in &self.pieces {
            all = in_a_row(&all, &line(p.impedance, p.angle * f, r))?;
        }
        referred(&all, &[r; 2], &[r, self.load])
    }
}

/// Half waves beside each other: every piece is a quarter of a wave of two
/// strips, with the far ends open.
#[derive(Clone, Debug, PartialEq)]
pub struct Coupled {
    /// Both strips alike, and against each other, ohm.
    pub pairs: Vec<[f64; 2]>,
    pub refer: f64,
}

/// A wider band than this is no longer met.
pub const WIDEST: f64 = 0.2;

impl Coupled {
    /// `band`: its width over its middle.
    pub fn of(response: Response, order: usize, refer: f64, band: f64) -> Option<Coupled> {
        let good = refer > 0.0 && refer.is_finite() && band > 0.0 && band <= WIDEST;
        let own = prototype(response, order).filter(|_| good && response.takes(order))?;
        let mut g = vec![1.0];
        g.extend(own);
        let pair = |i: usize| {
            let j = match i == 0 || i == order {
                true => (FRAC_PI_2 * band / (g[i] * g[i + 1])).sqrt(),
                false => FRAC_PI_2 * band / (g[i] * g[i + 1]).sqrt(),
            };
            [refer * (1.0 + j + j * j), refer * (1.0 - j + j * j)]
        };
        Some(Coupled {
            pairs: (0..=order).map(pair).collect(),
            refer,
        })
    }

    /// `f` over the middle of the band; `None` where a piece is a whole number
    /// of half waves long.
    pub fn at(&self, f: f64) -> Option<Matrix> {
        let (sin, cos) = (FRAC_PI_2 * f).sin_cos();
        if sin.abs() < 1e-9 {
            return None;
        }
        let r = self.refer;
        let mut chain = [ONE, NOTHING, NOTHING, ONE];
        for [alike, against] in &self.pairs {
            let (less, more) = (alike - against, alike + against);
            let a = ONE * (more / less * cos);
            let b = J * (0.5 * (less * less - more * more * cos * cos) / (less * sin));
            let c = J * (2.0 * sin / less);
            let [p, q, s, t] = chain;
            chain = [p * a + q * c, p * b + q * a, s * a + t * c, s * b + t * a];
        }
        let [a, b, c, d] = chain;
        let (b, c) = (b / r, c * r);
        let all = a + b + c + d;
        let entries = [a + b - c - d, ONE * 2.0, ONE * 2.0, b - a - c + d];
        Some(Matrix::of(2, |i, j| entries[2 * i + j] / all))
    }
}

/// What splits a wave or takes a part of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coupler {
    /// In two halves, with a resistance between the ends (E. J. Wilkinson
    /// 1960).
    Halves,
    /// Four quarter waves in a square: halves a quarter turn apart.
    Square,
    /// Two strips beside each other for a quarter of a wave, which hand over
    /// this part of the voltage.
    Beside(f64),
}

impl Coupler {
    /// The impedances of its lines, all a quarter of a wave long, and the
    /// resistance, ohm: of [`Coupler::Beside`] both strips alike, then against
    /// each other.
    pub fn values(self, refer: f64) -> Option<Vec<f64>> {
        if !(refer > 0.0 && refer.is_finite()) {
            return None;
        }
        match self {
            Coupler::Halves => Some(vec![SQRT_2 * refer, 2.0 * refer]),
            Coupler::Square => Some(vec![FRAC_1_SQRT_2 * refer, refer]),
            Coupler::Beside(c) if c > 0.0 && c < 1.0 => {
                let alike = refer * ((1.0 + c) / (1.0 - c)).sqrt();
                Some(vec![alike, refer * refer / alike])
            }
            Coupler::Beside(_) => None,
        }
    }

    /// Of the halves: into 1, out of 2 and 3. Of the square: into 1, on to 2,
    /// across to 3, nothing to 4. Of two strips: into 1, on to 2, handed over
    /// at 3 beside it, nothing to 4.
    pub fn at(self, f: f64, refer: f64) -> Option<Matrix> {
        let own = self.values(refer)?;
        let turn = FRAC_PI_2 * f;
        let sin = turn.sin();
        if sin.abs() < 1e-9 {
            return None;
        }
        let ports = if self == Coupler::Halves { 3 } else { 4 };
        let mut y = Matrix::zero(ports);
        let mut add = |i: usize, j: usize, own: c64, other: c64| {
            for (i, j, v) in [(i, i, own), (j, j, own), (i, j, other), (j, i, other)] {
                let sum = y.at(i, j) + v;
                y.set(i, j, sum);
            }
        };
        let of_line = |z: f64| (-J * (turn.cos() / sin / z), J * (1.0 / (sin * z)));
        match self {
            Coupler::Halves => {
                let (a, b) = of_line(own[0]);
                add(0, 1, a, b);
                add(0, 2, a, b);
                add(1, 2, ONE / own[1], -ONE / own[1]);
            }
            Coupler::Square => {
                for (i, j, z) in [
                    (0, 1, own[0]),
                    (1, 2, own[1]),
                    (2, 3, own[0]),
                    (3, 0, own[1]),
                ] {
                    let (a, b) = of_line(z);
                    add(i, j, a, b);
                }
            }
            Coupler::Beside(_) => {
                // Half of both kinds of wave: ports 1 and 2 are the ends of one
                // strip, 3 and 4 those of the other.
                let ((a, b), (c, d)) = (of_line(own[0]), of_line(own[1]));
                let (same, cross) = ((a + c) * 0.5, (a - c) * 0.5);
                let (on, over) = ((b + d) * 0.5, (b - d) * 0.5);
                y = Matrix::of(4, |i, j| match (i / 2 == j / 2, i % 2 == j % 2) {
                    (true, true) => same,
                    (true, false) => on,
                    (false, true) => cross,
                    (false, false) => over,
                });
            }
        }
        let refer = vec![ONE / refer; ports];
        let made = Scattering::from_admittance(y, refer, vec![true; ports]);
        made.ok().map(|s| s.s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decibel;

    fn held(s: Option<Matrix>) -> f64 {
        -decibel(s.unwrap().at(1, 0))
    }

    #[test]
    fn wide_and_narrow_pieces() {
        let s = Stepped::of(Response::Flat, 6, 50.0, [20.0, 120.0]).unwrap();
        let known = [11.863, 33.762, 44.275, 46.120, 32.411, 12.358];
        for (p, k) in s.pieces.iter().zip(known) {
            assert!((p.angle.to_degrees() - k).abs() < 2e-3, "{p:?} {k}");
        }
        assert!((held(s.at(1.6)) - 20.991).abs() < 2e-3);
        assert!(!s.is_short());
        assert_eq!(Stepped::of(Response::Flat, 6, 50.0, [60.0, 120.0]), None);
    }

    #[test]
    fn half_waves_beside_each_other() {
        let c = Coupled::of(Response::Ripple(0.5), 3, 50.0, 0.1).unwrap();
        let known = [[70.6048, 39.2355], [56.6407, 44.7687]];
        for (p, k) in c.pairs.iter().zip(known) {
            assert!((p[0] - k[0]).abs() < 1e-3 && (p[1] - k[1]).abs() < 1e-3);
        }
        assert!((c.pairs[0][0] - c.pairs[3][0]).abs() < 1e-9);
        assert!((held(c.at(0.9)) - 19.415).abs() < 2e-3);
        let inside = (0..=90).map(|i| held(c.at(0.955 + 0.001 * f64::from(i))));
        assert!((inside.fold(0.0, kangal_field::larger) - 0.488).abs() < 2e-3);
        assert_eq!(c.at(2.0), None);
    }

    #[test]
    fn waves_are_split() {
        let s = Coupler::Halves.at(0.8, 50.0).unwrap();
        for (i, j, known) in [(0, 0, -19.2828), (1, 0, -3.0618), (2, 1, -19.1163)] {
            assert!((decibel(s.at(i, j)) - known).abs() < 1e-3);
        }
        let s = Coupler::Square.at(1.0, 50.0).unwrap();
        assert!((s.at(1, 0) + J * FRAC_1_SQRT_2).norm() < 1e-9);
        assert!((s.at(2, 0) + ONE * FRAC_1_SQRT_2).norm() < 1e-9);
        assert!(s.at(0, 0).norm() < 1e-9 && s.at(3, 0).norm() < 1e-9);
        // 10 dB to the strip beside it, at the same end.
        let s = Coupler::Beside(0.1f64.sqrt()).at(1.0, 50.0).unwrap();
        assert!((decibel(s.at(2, 0)) + 10.0).abs() < 1e-9);
        assert!((s.at(1, 0).norm_sqr() - 0.9).abs() < 1e-9);
        assert!(s.at(0, 0).norm() < 1e-9 && s.at(3, 0).norm() < 1e-9);
    }
}
