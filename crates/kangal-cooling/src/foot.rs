// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat of a small chip that spreads in the foot of a sink
//! (docs/design/cooling-items.md, "The foot").

use std::f64::consts::PI;
use std::sync::OnceLock;

/// Terms of the series; enough from a tenth of the width of the plate on.
const TERMS: usize = 150;

/// A round plate with a round source in its middle, its rim closed. Other
/// shapes count as the round one of the same area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foot {
    /// m².
    pub source: f64,
    pub area: f64,
    /// m.
    pub thickness: f64,
    /// W/(m·K).
    pub conductivity: f64,
}

/// `J_n(x)`, by its integral over even steps: exact to rounding for a
/// periodic function.
fn bessel(n: f64, x: f64) -> f64 {
    const STEPS: usize = 600;
    let of = |i: usize| {
        let turn = (i as f64 + 0.5) * PI / STEPS as f64;
        (n * turn - x * turn.sin()).cos()
    };
    (0..STEPS).map(of).sum::<f64>() / STEPS as f64
}

/// The places above 0 where `J_1` is 0, and `J_0` there.
fn zeros() -> &'static [[f64; 2]] {
    static ZEROS: OnceLock<Vec<[f64; 2]>> = OnceLock::new();
    ZEROS.get_or_init(|| {
        let of = |i: usize| {
            let first = PI * (i as f64 + 0.25);
            let mut x = first - 3.0 / (8.0 * first);
            for _ in 0..4 {
                x -= 2.0 * bessel(1.0, x) / (bessel(0.0, x) - bessel(2.0, x));
            }
            [x, bessel(0.0, x)]
        };
        (1..=TERMS).map(of).collect()
    })
}

impl Foot {
    /// Is the source smaller than the plate, and not too small for the terms
    /// taken?
    pub fn is_known(&self) -> bool {
        let part = (self.source / self.area).sqrt();
        (0.1..=1.0).contains(&part)
    }

    /// K/W from the mean of the source to the other side of the plate when
    /// that gives its heat off through `beyond` K/W, evenly over the plate; the
    /// plate itself and the crowding under the source. `beyond` is not in it.
    pub fn resistance(&self, beyond: f64) -> f64 {
        self.thickness / (self.conductivity * self.area) + self.crowding(beyond).0
    }

    /// Of the mean and the middle of the source: what the heat loses because
    /// it starts on less than the whole plate.
    fn crowding(&self, beyond: f64) -> (f64, f64) {
        let b = (self.area / PI).sqrt();
        let e = (self.source / self.area).sqrt();
        let film = 1.0 / (beyond * self.area);
        let (biot, thick) = (film * b / self.conductivity, self.thickness / b);
        let (mut mean, mut middle) = (0.0, 0.0);
        for [l, own] in zeros() {
            let deep = (l * thick).tanh();
            // Straight through to a cold side `tanh`, only outwards in a plate whose other side
            // gives nothing off `coth`.
            let through = (deep + l / biot) / (1.0 + l / biot * deep);
            let at = bessel(1.0, l * e);
            mean += 4.0 * at * at / (e * e * l.powi(3) * own * own) * through;
            middle += 2.0 * at / (e * l * l * own * own) * through;
        }
        let whole = 1.0 / (PI * self.conductivity * b);
        (whole * mean, whole * middle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::near;

    fn round(a: f64, b: f64, thickness: f64, conductivity: f64) -> Foot {
        Foot {
            source: PI * a * a,
            area: PI * b * b,
            thickness,
            conductivity,
        }
    }

    /// The same series with 20 000 terms, worked out apart from the program.
    #[test]
    fn a_chip_on_a_plate() {
        let beyond = 1.0 / (1000.0 * PI * 0.02 * 0.02);
        for (k, even, mean, middle) in [
            (200.0, 0.807_711, 0.286_932, 0.356_083),
            (25.0, 0.891_268, 1.996_699, 2.500_477),
        ] {
            let foot = round(0.005, 0.02, 0.003, k);
            let found = foot.crowding(beyond);
            near(found.0, mean, 1e-4);
            near(found.1, middle, 3e-4);
            near(foot.resistance(beyond) + beyond, even + mean, 1e-4);
        }
    }

    /// In a thin plate that gives little off the heat runs outwards only: conduction in a disc,
    /// `(ln(b / a) - 1/2 + (a / b)² / 2) / (2 pi k t)`.
    #[test]
    fn a_thin_plate_crowds_as_a_disc() {
        let foot = round(0.005, 0.02, 1e-4, 200.0);
        let beyond = 1.0 / (0.01 * foot.area);
        let disc = (4f64.ln() - 0.5 + 0.5 / 16.0) / (2.0 * PI * 200.0 * 1e-4);
        near(disc, 7.301_586, 1e-6);
        near(foot.crowding(beyond).0, disc, 1e-3);
        // A thinner one spreads worse.
        let thinner = round(0.005, 0.02, 5e-5, 200.0);
        near(thinner.crowding(beyond).0, 2.0 * disc, 1e-3);
    }

    #[test]
    fn a_whole_plate_crowds_nothing() {
        let foot = round(0.02, 0.02, 0.003, 200.0);
        assert!(foot.crowding(0.8).0.abs() < 1e-12);
        assert!(foot.is_known());
        assert!(!round(0.03, 0.02, 0.003, 200.0).is_known());
        assert!(!round(0.001, 0.02, 0.003, 200.0).is_known());
    }

    /// Going to the half space, `8 / (3 pi²)` of `1 / (k a)`.
    #[test]
    fn a_small_source_on_a_thick_plate() {
        let foot = round(0.001, 0.02, 0.2, 1.0);
        let beyond = 1.0 / (1e9 * foot.area);
        near(0.001 * foot.crowding(beyond).0, 0.2524, 5e-4);
    }
}
