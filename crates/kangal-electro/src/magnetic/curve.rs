// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curve of soft iron: `H` over `B` as a smooth function that never
//! falls. Between the points it is a cubic whose slopes keep it from
//! swinging (F. N. Fritsch and J. Butland, SIAM J. Sci. Stat. Comput. 5
//! (1984) 300); beyond the last point the iron is full and adds nothing.

use crate::{ElectroError, MU_0};

/// `H` (A/mm) over `B` (V·s/mm²), from (0, 0) on.
#[derive(Clone, Debug, PartialEq)]
pub struct BhCurve {
    b: Vec<f64>,
    h: Vec<f64>,
    slope: Vec<f64>,
    /// The energy up to each point, J/mm³.
    energy: Vec<f64>,
}

/// The curve at a flux density.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    /// A/mm.
    pub h: f64,
    /// dH/dB.
    pub slope: f64,
    /// J/mm³.
    pub energy: f64,
}

impl BhCurve {
    /// Through points `[H, B]` in A/mm and V·s/mm², both rising. The origin
    /// may be left out.
    pub fn new(points: &[[f64; 2]]) -> Result<BhCurve, ElectroError> {
        let (mut h, mut b) = (vec![0.0], vec![0.0]);
        for p in points.iter().filter(|p| **p != [0.0, 0.0]) {
            h.push(p[0]);
            b.push(p[1]);
        }
        let rises =
            |v: &[f64]| v.windows(2).all(|w| w[1] > w[0]) && v.iter().all(|v| v.is_finite());
        if h.len() < 2 || !rises(&h) || !rises(&b) {
            return Err(ElectroError::BadValue(
                "a B-H curve that does not rise all the way".into(),
            ));
        }
        let secant: Vec<f64> = (1..b.len())
            .map(|i| (h[i] - h[i - 1]) / (b[i] - b[i - 1]))
            .collect();
        let last = secant.len();
        let slope: Vec<f64> = (0..b.len())
            .map(|i| match i {
                0 => secant[0],
                i if i == last => secant[last - 1],
                i => {
                    let (before, after) = (b[i] - b[i - 1], b[i + 1] - b[i]);
                    let (first, second) = (2.0 * after + before, after + 2.0 * before);
                    (first + second) / (first / secant[i - 1] + second / secant[i])
                }
            })
            .collect();
        let mut energy = vec![0.0];
        for i in 1..b.len() {
            let d = b[i] - b[i - 1];
            let own = 0.5 * d * (h[i] + h[i - 1]) + d * d / 12.0 * (slope[i - 1] - slope[i]);
            energy.push(energy[i - 1] + own);
        }
        Ok(BhCurve {
            b,
            h,
            slope,
            energy,
        })
    }

    /// The last flux density of the points, V·s/mm².
    pub fn end(&self) -> f64 {
        self.b[self.b.len() - 1]
    }

    /// The flux density at which the curve holds the energy `w` >= 0, J/mm³.
    pub fn holding(&self, w: f64) -> f64 {
        let last = self.b.len() - 1;
        if w >= self.energy[last] {
            // h d + d² / (2 μ0) = what is left
            let (h, left) = (self.h[last], w - self.energy[last]);
            return self.b[last] + 2.0 * left / (h + (h * h + 2.0 * left / MU_0).sqrt());
        }
        let i = self.energy.partition_point(|v| *v <= w).max(1) - 1;
        let (mut low, mut high) = (self.b[i], self.b[i + 1]);
        let mut b = 0.5 * (low + high);
        for _ in 0..100 {
            let at = self.at(b);
            if at.energy > w {
                high = b;
            } else {
                low = b;
            }
            let next = b - (at.energy - w) / at.h;
            let next = match next > low && next < high {
                true => next,
                false => 0.5 * (low + high),
            };
            let moved = (next - b).abs();
            b = next;
            if moved <= 1e-15 * b {
                break;
            }
        }
        b
    }

    /// The curve at the flux density `b` >= 0, V·s/mm².
    pub fn at(&self, b: f64) -> At {
        let last = self.b.len() - 1;
        if b >= self.b[last] {
            let (d, slope) = (b - self.b[last], 1.0 / MU_0);
            return At {
                h: self.h[last] + slope * d,
                slope,
                energy: self.energy[last] + d * (self.h[last] + 0.5 * slope * d),
            };
        }
        let i = self.b.partition_point(|v| *v <= b).max(1) - 1;
        let d = self.b[i + 1] - self.b[i];
        let s = (b - self.b[i]) / d;
        // H = h + s (m0 d) + s² c + s³ e
        let (m0, m1) = (d * self.slope[i], d * self.slope[i + 1]);
        let rise = self.h[i + 1] - self.h[i];
        let c = 3.0 * rise - 2.0 * m0 - m1;
        let e = m0 + m1 - 2.0 * rise;
        let h = self.h[i] + s * (m0 + s * (c + s * e));
        let whole = self.h[i] + s * (m0 / 2.0 + s * (c / 3.0 + s * e / 4.0));
        At {
            h,
            slope: (m0 + s * (2.0 * c + 3.0 * s * e)) / d,
            energy: self.energy[i] + d * s * whole,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iron() -> BhCurve {
        let points = [[0.2, 1.0e-6], [0.3, 1.2e-6], [1.0, 1.5e-6], [6.0, 1.7e-6]];
        BhCurve::new(&points).unwrap()
    }

    #[test]
    fn the_curve_goes_through_its_points_and_never_falls() {
        let c = iron();
        assert!((c.at(1.2e-6).h - 0.3).abs() < 1e-12);
        let mut last = -1.0;
        for i in 0..400 {
            let at = c.at(2e-6 * f64::from(i) / 400.0);
            assert!(at.h > last && at.slope > 0.0, "{i}");
            last = at.h;
        }
        // Beyond the end as empty space.
        let more = c.at(1.8e-6);
        assert!((more.h - 6.0 - 1e-7 / MU_0).abs() < 1e-9);
    }

    #[test]
    fn slope_and_energy_belong_to_the_curve() {
        let c = iron();
        for b in [0.3e-6, 1.1e-6, 1.6e-6, 1.9e-6] {
            let d = 1e-11;
            let (low, high) = (c.at(b - d), c.at(b + d));
            let slope = (high.h - low.h) / (2.0 * d);
            assert!((slope / c.at(b).slope - 1.0).abs() < 1e-4, "{b}");
            let h = (high.energy - low.energy) / (2.0 * d);
            assert!((h / c.at(b).h - 1.0).abs() < 1e-4, "{b}");
        }
    }

    #[test]
    fn a_curve_that_turns_back_is_refused() {
        assert!(BhCurve::new(&[[1.0, 1.0], [2.0, 0.9]]).is_err());
        assert!(BhCurve::new(&[]).is_err());
    }
}
