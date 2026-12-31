// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first ice on a body that stays cold: it lets heat through, so all freezes until the layer
//! is so thick that water shows on it (T. G. Myers 2001, S. Ozgen and M. Canibek 2008; the time in
//! closed form, docs/design/flow-ice.md).

use crate::{Spot, CLEAR, MELTS};

/// W/(m K), of ice.
const LEADS: f64 = 2.18;

/// A body that is kept at a temperature below 0 °C.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cold {
    pub at: f64,
}

impl Cold {
    /// How thick clear ice is after `time` s on a wall where `water` kg/(m² s) can freeze and that
    /// loses `loses` W/m² to the air while it is wet, m; and how thick when water showed first,
    /// `None` when it did not.
    pub fn grown(&self, water: f64, loses: f64, time: f64) -> (f64, Option<f64>) {
        let all = water * time / CLEAR;
        let spare = water * MELTS - loses;
        if spare <= 0.0 || self.at >= 0.0 {
            return (all, None);
        }
        let first = LEADS * -self.at / spare;
        let shows = CLEAR * first / water;
        if shows >= time {
            return (all, None);
        }
        // B' = a/B + e
        let a = LEADS * -self.at / (CLEAR * MELTS);
        let e = loses / (CLEAR * MELTS);
        let after = |b: f64| {
            let x = e * b / a;
            // Near no loss the closed form is a difference of large numbers.
            if x.abs() < 1e-4 {
                (b * b - first * first) / (2.0 * a)
                    - e * (b.powi(3) - first.powi(3)) / (3.0 * a * a)
            } else {
                (b - first) / e - a / (e * e) * ((a + e * b) / (a + e * first)).ln()
            }
        };
        // Where the air warms it no layer grows beyond a / -e.
        let end = if e < 0.0 { -a / e } else { f64::INFINITY };
        let (mut low, mut high) = (first, all.min(end));
        for _ in 0..200 {
            let middle = 0.5 * (low + high);
            match shows + after(middle) < time {
                true => low = middle,
                false => high = middle,
            }
        }
        (0.5 * (low + high), Some(first))
    }

    /// The ice on `spot` after `time` s, as a mean over it, kg/(m² s).
    pub fn ice(&self, spot: &Spot, dries: f64, time: f64) -> f64 {
        let water = spot.has() - dries;
        if water <= 0.0 {
            return 0.0;
        }
        let (thick, _) = self.grown(water, spot.loses(), time);
        (thick * CLEAR / time).min(water)
    }
}
