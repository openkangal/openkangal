// SPDX-License-Identifier: AGPL-3.0-or-later
//! A layer that gives its heat off by radiation alone
//! (docs/design/melting-and-sintering.md, "Radiation").

use super::RADIATION;

/// One side of a layer that radiates into a room; it is as warm below as above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Radiating {
    /// The heat that warms 1 mm³ by 1 K, J/(mm³·K).
    pub holds: f64,
    /// mm
    pub thick: f64,
    /// Its emissivity, 0 to 1.
    pub shines: f64,
    /// K
    pub room: f64,
}

/// The room over the layer below which the rest of the integral is a series.
const COLD: f64 = 0.3;

impl Radiating {
    /// K⁴/s it cools by for each K⁴ it is over the room.
    fn rate(&self) -> f64 {
        self.shines * RADIATION / (self.holds * self.thick)
    }

    /// The integral of `1/(T⁴ - room⁴)` from `t` to infinity, 1/K³.
    fn left(&self, t: f64) -> f64 {
        let s = self.room;
        let x = s / t;
        if x < COLD {
            let part = |k: i32| x.powi(4 * k) / f64::from(4 * k + 3);
            return (0..12).map(part).sum::<f64>() / t.powi(3);
        }
        (0.5 * ((t + s) / (t - s)).ln() - x.atan()) / (2.0 * s.powi(3))
    }

    /// Seconds it takes from `from` down to `to`, K; both above the room.
    pub fn time(&self, from: f64, to: f64) -> f64 {
        (self.left(to) - self.left(from)) / self.rate()
    }

    /// How warm it is `time` seconds after it was `from`, K.
    pub fn after(&self, from: f64, time: f64) -> f64 {
        if from <= self.room || time <= 0.0 {
            return from;
        }
        let (mut lo, mut hi) = (self.room, from);
        for _ in 0..200 {
            let mid = 0.5 * (lo + hi);
            if mid <= lo || mid >= hi {
                break;
            }
            match self.time(from, mid) > time {
                true => lo = mid,
                false => hi = mid,
            }
        }
        hi
    }

    /// W that hold `area` mm² of it at `t`.
    pub fn holding(&self, t: f64, area: f64) -> f64 {
        self.shines * RADIATION * (t.powi(4) - self.room.powi(4)) * area
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plate(room: f64) -> Radiating {
        Radiating {
            holds: 0.0043,
            thick: 2.0,
            shines: 0.7,
            room,
        }
    }

    #[test]
    fn a_plate_cools_as_the_closed_form_says() {
        assert!((plate(0.0).after(1300.0, 600.0) - 485.046_809).abs() < 1e-5);
        assert!((plate(1000.0).after(1300.0, 600.0) - 1000.003_112).abs() < 1e-5);
        assert!((plate(300.0).time(1300.0, plate(300.0).after(1300.0, 50.0)) - 50.0).abs() < 1e-6);
    }

    #[test]
    fn both_ways_to_the_integral_agree() {
        let own = plate(300.0);
        let [a, b] = [1000.0 - 1e-6, 1000.0 + 1e-6].map(|t| own.left(t));
        assert!((a / b - 1.0).abs() < 1e-7);
    }

    #[test]
    fn it_takes_so_much_to_hold_it_warm() {
        let own = plate(500.0);
        assert!((own.holding(1000.0, 150.0 * 150.0) - 837.266).abs() < 1e-3);
    }
}
