// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two equal strips beside each other. A wave in which both swing alike sees
//! another impedance than one in which they swing against each other.
//!
//! * Midway between two planes, without thickness, exactly: S. B. Cohn, IRE
//!   Trans. Microw. Theory Tech. 3 (1955) 29.
//! * On a board, at rest and without thickness: M. Kirschning, R. H. Jansen,
//!   IEEE Trans. Microw. Theory Tech. 32 (1984) 83, for a width of 0.1 to 10,
//!   a gap of 0.1 to 10 boards and a permittivity of 1 to 18.

use super::{elliptic, microstrip, width_for};
use crate::Z0;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair {
    /// Of a strip, mm.
    pub width: f64,
    /// Between them, mm.
    pub gap: f64,
    /// Of the board, or the distance of both planes, mm.
    pub height: f64,
    /// Do they lie between two planes, not on a board?
    pub between: bool,
    pub permittivity: f64,
}

/// ohm, of one strip against the ground, and the permittivity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PairValues {
    /// Both swing alike.
    pub alike: f64,
    pub alike_permittivity: f64,
    /// They swing against each other.
    pub against: f64,
    pub against_permittivity: f64,
}

impl PairValues {
    /// Of a source between the two strips.
    pub fn differential(&self) -> f64 {
        2.0 * self.against
    }

    /// Of both strips together against the ground.
    pub fn common(&self) -> f64 {
        0.5 * self.alike
    }

    /// The most a quarter of a wave of them hands over, as a part of the
    /// voltage.
    pub fn coupling(&self) -> f64 {
        (self.alike - self.against) / (self.alike + self.against)
    }
}

/// `K(k') / K(k)`.
fn under(k: f64) -> f64 {
    let other = ((1.0 - k) * (1.0 + k)).sqrt();
    elliptic(k) / elliptic(other)
}

/// The constants are those of the paper.
fn on_board(u: f64, g: f64, e: f64) -> PairValues {
    let alone = microstrip::at_rest(u, e);
    // Times the square root of the permittivity: with nothing between.
    let empty = microstrip::alone(u);
    let near = (-g).exp();
    let v = u * (20.0 + g * g) / (10.0 + g * g) + g * near;
    let ee = microstrip::at_rest(v, e);
    let d = 0.593 + 0.694 * (-0.562 * u).exp();
    let b = 0.747 * e / (0.15 + e);
    let c = b - (b - 0.207) * (-0.414 * u).exp();
    let half = 0.5 * (e + 1.0);
    let a = 0.7287 * (alone - half) * (1.0 - (-0.179 * u).exp());
    let eo = alone + (half + a - alone) * (-c * g.powf(d)).exp();

    let g10 = |s: f64| (g.powi(10) / (1.0 + (g / s).powi(10))).ln();
    let q1 = 0.8695 * u.powf(0.194);
    let q2 = 1.0 + 0.7519 * g + 0.189 * g.powf(2.31);
    let q3 = 0.1975 + (16.6 + (8.4 / g).powi(6)).powf(-0.387) + g10(3.4) / 241.0;
    let q4 = 2.0 * q1 / q2 / (near * u.powf(q3) + (2.0 - near) * u.powf(-q3));
    let q5 = 1.794 + 1.14 * (1.0 + 0.638 / (g + 0.517 * g.powf(2.43))).ln();
    let q6 = 0.2305 + g10(5.8) / 281.3 + (1.0 + 0.598 * g.powf(1.154)).ln() / 5.1;
    let q7 = (10.0 + 190.0 * g * g) / (1.0 + 82.3 * g.powi(3));
    let q8 = (-6.5 - 0.95 * g.ln() - (g / 0.15).powi(5)).exp();
    let q9 = q7.ln() * (q8 + 1.0 / 16.5);
    let q10 = q4 - q5 / q2 * (u.ln() * q6 * u.powf(-q9)).exp();
    let of = |e: f64, q: f64| empty / e.sqrt() / (1.0 - empty * q / Z0);
    PairValues {
        alike: of(ee, q4),
        alike_permittivity: ee,
        against: of(eo, q10),
        against_permittivity: eo,
    }
}

impl Pair {
    /// `None` when it is no pair, or outside of what the formulas are for.
    pub fn values(&self) -> Option<PairValues> {
        let sizes = [self.width, self.gap, self.height];
        let good = sizes.iter().all(|v| *v > 0.0 && v.is_finite()) && self.permittivity >= 1.0;
        if !good {
            return None;
        }
        let (u, g, e) = (
            self.width / self.height,
            self.gap / self.height,
            self.permittivity,
        );
        if !self.between {
            let range = 0.1 * (1.0 - 1e-9)..=10.0 * (1.0 + 1e-9);
            let known = range.contains(&u) && range.contains(&g) && e <= 18.0;
            return known.then(|| on_board(u, g, e));
        }
        let (one, both) = ((0.5 * PI * u).tanh(), (0.5 * PI * (u + g)).tanh());
        let of = |k: f64| 0.25 * Z0 / e.sqrt() * under(k);
        Some(PairValues {
            alike: of(one * both),
            alike_permittivity: e,
            against: of(one / both),
            against_permittivity: e,
        })
    }

    /// With the width and the gap that have these impedances of one strip,
    /// both alike and against each other.
    pub fn with_impedances(self, alike: f64, against: f64) -> Option<Pair> {
        if !(alike > against && against > 0.0) {
            return None;
        }
        // Between planes any size; on a board what the formulas are for.
        let limits = match self.between {
            true => [1e-3, 100.0],
            false => [0.1, 10.0],
        };
        let limits = limits.map(|v| v * self.height);
        let mut at = Pair {
            width: self.height,
            gap: self.height,
            ..self
        };
        at.values()?;
        let miss = |at: &Pair| {
            let v = at.values()?;
            Some(
                (v.alike / alike - 1.0)
                    .abs()
                    .max((v.against / against - 1.0).abs()),
            )
        };
        for _ in 0..200 {
            // Alike falls with the width, the coupling with the gap.
            let of = |width: f64| Pair { width, ..at };
            let width = |w: f64| of(w).values().map_or(f64::NAN, |v| v.alike);
            at.width = width_for(alike, limits, width)?;
            let of = |gap: f64| Pair { gap, ..at };
            let gap = |g: f64| of(g).values().map_or(f64::NAN, |v| v.coupling());
            at.gap = width_for((alike - against) / (alike + against), limits, gap)?;
            if miss(&at)? < 1e-6 {
                return Some(at);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(e: f64, width: f64, gap: f64, between: bool) -> Pair {
        Pair {
            width,
            gap,
            height: 1.0,
            between,
            permittivity: e,
        }
    }

    #[test]
    fn strips_between_planes() {
        let v = pair(2.2, 0.8, 0.1, true).values().unwrap();
        assert!((v.alike - 59.52821).abs() < 1e-3 && (v.against - 38.32209).abs() < 1e-3);
        assert!((v.differential() - 76.64418).abs() < 2e-3);
        let back = pair(2.2, 1.0, 1.0, true).with_impedances(59.52821, 38.32209);
        let back = back.unwrap();
        assert!((back.width - 0.8).abs() < 1e-3 && (back.gap - 0.1).abs() < 1e-3);
    }

    /// Against charges on the strips, worked out outside this program, the
    /// formulas are off by 0.3 %.
    #[test]
    fn strips_on_a_board() {
        for (e, u, g, known) in [
            (9.8, 1.0, 0.5, [59.6421, 7.1333, 37.3082, 5.7244]),
            (4.3, 1.8, 0.6, [60.9243, 3.4759, 42.2558, 2.8968]),
            (2.2, 3.0, 0.2, [60.4196, 1.9614, 36.1535, 1.7153]),
        ] {
            let v = pair(e, u, g, false).values().unwrap();
            let own = [
                v.alike,
                v.alike_permittivity,
                v.against,
                v.against_permittivity,
            ];
            for (a, b) in own.iter().zip(known) {
                assert!((a / b - 1.0).abs() < 1e-4, "{own:?} {known:?}");
            }
        }
        assert_eq!(pair(4.3, 1.0, 0.05, false).values(), None);
    }
}
