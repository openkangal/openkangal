// SPDX-License-Identifier: AGPL-3.0-or-later
//! A row of equal holes under a flat wall that takes up heat evenly, with no
//! heat leaving below: images of line sources, with the next term for the hole
//! wall being of one temperature.

use super::above_zero;
use std::f64::consts::PI;

/// mm, W/mm2, W/(mm K).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub diameter: f64,
    /// From hole to hole.
    pub pitch: f64,
    /// From the wall to the middle of the holes.
    pub depth: f64,
    /// What the wall takes up, as the mean over the cycle.
    pub heat: f64,
    pub conductivity: f64,
}

/// Differences of temperature, K.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowHeat {
    /// The mean of the wall over the wall of the holes.
    pub mean: f64,
    /// The hottest place of the wall over the coldest.
    pub uneven: f64,
}

impl Row {
    /// `None` outside of where the formula was held against a computed field:
    /// at least 1.5 diameters deep and 3 diameters apart.
    pub fn heat(&self) -> Option<RowHeat> {
        let (d, w, z, q, k) = (
            self.diameter,
            self.pitch,
            self.depth,
            self.heat,
            self.conductivity,
        );
        let within = z >= 1.5 * d * (1.0 - 1e-9) && w >= 3.0 * d * (1.0 - 1e-9);
        if !above_zero(&[d, w, z, q, k]) || !within {
            return None;
        }
        // ln sinh x, also where sinh x itself is too large to be written.
        let ln_sinh = |x: f64| x + (-(-2.0 * x).exp_m1()).ln() - 2f64.ln();
        let pole = q * PI * d * d / (k * w);
        let mean = 2.0 * q * z / k
            - q * w / (2.0 * PI * k) * ((2.0 * PI * d / w).ln() + ln_sinh(2.0 * PI * z / w))
            - pole / 8.0;
        let uneven =
            -q * w / (PI * k) * (PI * z / w).tanh().ln() + pole / (2.0 * (2.0 * PI * z / w).sinh());
        Some(RowHeat { mean, uneven })
    }

    /// How much hotter the wall of a hole is than its water, for a transfer in
    /// W/(mm2 K).
    pub fn into_water(&self, transfer: f64) -> Option<f64> {
        let values = [self.diameter, self.pitch, self.heat, transfer];
        above_zero(&values).then(|| self.heat * self.pitch / (PI * self.diameter * transfer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(diameter: f64, pitch: f64, depth: f64) -> Row {
        Row {
            diameter,
            pitch,
            depth,
            heat: 0.05,
            conductivity: 0.035,
        }
    }

    /// Against a field computed by differences on a fine grid: 26.520 and
    /// 0.6426, 19.404 and 1.8274, 26.299 and 3.5295.
    #[test]
    fn a_row_of_holes_cools_a_wall() {
        for (r, mean, uneven) in [
            (row(10.0, 30.0, 20.0), 26.388, 0.6407),
            (row(10.0, 30.0, 15.0), 19.257, 1.8275),
            (row(8.0, 40.0, 16.0), 26.246, 3.5387),
        ] {
            let h = r.heat().unwrap();
            assert!((h.mean - mean).abs() < 6e-4, "{h:?}");
            assert!((h.uneven - uneven).abs() < 6e-5, "{h:?}");
        }
    }

    #[test]
    fn outside_of_its_range_it_says_nothing() {
        assert_eq!(row(10.0, 30.0, 14.0).heat(), None);
        assert_eq!(row(10.0, 25.0, 20.0).heat(), None);
        assert_eq!(row(f64::NAN, 30.0, 20.0).heat(), None);
        // Far below its limits it stays a number.
        assert!(row(1.0, 3.0, 900.0).heat().unwrap().mean.is_finite());
        let water = row(10.0, 30.0, 20.0).into_water(0.01).unwrap();
        assert!((water - 0.05 * 30.0 / (PI * 10.0 * 0.01)).abs() < 1e-12);
    }
}
