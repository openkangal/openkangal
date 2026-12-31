// SPDX-License-Identifier: AGPL-3.0-or-later
//! Known sections of blades: half the thickness along the blade, from measured families
//! (docs/design/bladed-wheel.md, "Known sections").
//!
//! The four-digit family is that of NACA report 460; the ordinates of the 65-010 thickness are
//! those of R. L. Carmichael's recomputed tables of NACA report 824, public domain. Another
//! thickness is drawn by scaling, nearly right from 6 to 12 %.

use serde::{Deserialize, Serialize};

/// How the thickness runs along a blade.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Section {
    /// By the numbers of the wheel: edges, thickest place, nose.
    #[default]
    Typed,
    FourDigit,
    /// For flows below the speed of sound that slow down: fans and compressors.
    Series65,
}

/// Way along the blade in %, half thickness in % of the chord.
#[cfg(test)]
const SERIES_65: [[f64; 2]; 26] = [
    [0.0, 0.0],
    [0.5, 0.7697],
    [0.75, 0.9278],
    [1.25, 1.1616],
    [2.5, 1.5748],
    [5.0, 2.1794],
    [7.5, 2.6491],
    [10.0, 3.0418],
    [15.0, 3.6681],
    [20.0, 4.1435],
    [25.0, 4.5020],
    [30.0, 4.7605],
    [35.0, 4.9247],
    [40.0, 4.9981],
    [45.0, 4.9631],
    [50.0, 4.8089],
    [55.0, 4.5309],
    [60.0, 4.1471],
    [65.0, 3.6822],
    [70.0, 3.1537],
    [75.0, 2.5828],
    [80.0, 1.9850],
    [85.0, 1.3834],
    [90.0, 0.8064],
    [95.0, 0.3010],
    [100.0, 0.0],
];
/// Of the smooth function.
const LARGEST_65: f64 = 5.000_96;
/// Half the thickness of the four-digit family over the whole, at 30 %.
const LARGEST_FOUR: f64 = 0.500_144;

/// Chebyshev numbers over `2 q - 1`, `q` the root of the way: times `q (1 - q²)` they give the
/// table within 0.005 % of the chord. One smooth function, as the faces of a blade need it.
const SMOOTH_65: [f64; 11] = [
    10.570_131, -1.441_087, -2.183_36, -2.534_916, -0.861_422, -0.437_653, -0.257_69, -0.106_345,
    -0.187_628, -0.060_059, -0.035_856,
];

/// Half thickness of the 65-010 in % of the chord at the root `q` of the way.
fn series_65(q: f64) -> f64 {
    let x = 2.0 * q - 1.0;
    // Clenshaw's sum.
    let (mut a, mut b) = (0.0, 0.0);
    for c in SMOOTH_65[1..].iter().rev() {
        (a, b) = (2.0 * x * a - b + c, a);
    }
    q * (1.0 - q * q) * (x * a - b + SMOOTH_65[0])
}

impl Section {
    pub const ALL: [Section; 3] = [Section::Typed, Section::FourDigit, Section::Series65];

    /// Half the thickness at the part `x` of the blade over the largest whole one; `None`: the
    /// numbers of the wheel tell it.
    pub fn half(self, x: f64) -> Option<f64> {
        let x = x.clamp(0.0, 1.0);
        Some(match self {
            Section::Typed => return None,
            Section::FourDigit => {
                let rest = x * (-0.1260 + x * (-0.3516 + x * (0.2843 - 0.1015 * x)));
                5.0 * (0.2969 * x.sqrt() + rest) * 0.5 / LARGEST_FOUR
            }
            Section::Series65 => 0.5 * series_65(x.sqrt()) / LARGEST_65,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_are_those_of_the_reports() {
        // 10 % thick: half in % of the chord.
        let four = |x: f64| 10.0 * Section::FourDigit.half(x).unwrap() * LARGEST_FOUR / 0.5;
        assert!((four(0.3) - 5.00144).abs() < 1e-5, "{}", four(0.3));
        assert!((four(1.0) - 0.105).abs() < 1e-9);
        let own = |x: f64| 10.0 * Section::Series65.half(x).unwrap() * LARGEST_65 / 5.0;
        for [x, y] in SERIES_65 {
            let found = own(x / 100.0);
            assert!((found - y).abs() < 0.005, "{x}: {found}");
        }
        // Its nose is round, the table has a radius of 0.6242 %.
        let radius = (own(1e-6) / 100.0).powi(2) / 2e-6;
        assert!((100.0 * radius - 0.6242).abs() < 0.08, "{radius}");
        // The area by straight lines between the points of the table.
        let strips = SERIES_65.windows(2);
        let area: f64 = strips
            .map(|w| (w[0][1] + w[1][1]) * (w[1][0] - w[0][0]))
            .sum();
        assert!((area / 1e4 - 0.064_958_1).abs() < 1e-7, "{area}");
        // Between two points it does not swing.
        for k in 0..1000 {
            let x = k as f64 / 1000.0;
            assert!((0.0..=5.02).contains(&own(x)), "{x}: {}", own(x));
        }
    }
}
