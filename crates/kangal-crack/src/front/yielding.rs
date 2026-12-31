// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal that yields around the front (docs/design/cracks.md, "Yielding"):
//! the stress and the work of a strain that was reached straight on. As long
//! as loads only grow, that is what the metal does, and J keeps its meaning
//! (J. R. Rice 1968).

use super::tip::{Elastic, Grid};
use crate::error::CrackError;

/// The stress at which a metal yields, over the plastic strain it has seen.
#[derive(Clone, Debug, PartialEq)]
pub struct Yields {
    /// `[plastic strain, true stress]`: from strain 0 on, rising strains and
    /// stresses that do not fall. It holds its last stress.
    points: Vec<[f64; 2]>,
}

impl Yields {
    pub fn new(points: Vec<[f64; 2]>) -> Result<Yields, CrackError> {
        let begins = points.first().is_some_and(|p| p[0] == 0.0 && p[1] > 0.0);
        let rises = |w: &[[f64; 2]]| w[1][0] > w[0][0] && w[1][1] >= w[0][1];
        let finite = points.iter().flatten().all(|v| v.is_finite());
        match begins && finite && points.windows(2).all(rises) {
            true => Ok(Yields { points }),
            false => Err(CrackError::Input("the stress at which the metal yields")),
        }
    }

    /// The plastic strain of a von Mises stress that would be `elastic` without
    /// yielding, the stress then and the work of yielding. `stiff` is three
    /// times the shear modulus.
    fn at(&self, elastic: f64, stiff: f64) -> (f64, f64, f64) {
        let mut work = 0.0;
        for (i, &[p, y]) in self.points.iter().enumerate() {
            // Straight to the next point, level after the last.
            let next = self.points.get(i + 1);
            let slope = next.map_or(0.0, |n| (n[1] - y) / (n[0] - p));
            let more = ((elastic - stiff * p - y) / (stiff + slope)).max(0.0);
            let ends = next.map_or(f64::INFINITY, |n| n[0] - p);
            if more <= ends {
                let stress = y + slope * more;
                return (p + more, stress, work + 0.5 * (y + stress) * more);
            }
            work += next.map_or(0.0, |n| 0.5 * (y + n[1]) * ends);
        }
        (0.0, elastic, 0.0)
    }

    /// Takes `stress`, that of an elastic body, down to what the metal
    /// carries, and gives the work of yielding, N mm/mm³.
    pub(super) fn give(&self, stress: &mut Grid, elastic: &Elastic) -> f64 {
        let mean = (stress[0][0] + stress[1][1] + stress[2][2]) / 3.0;
        let mut square = 0.0;
        for (i, row) in stress.iter().enumerate() {
            for (j, s) in row.iter().enumerate() {
                let own = if i == j { s - mean } else { *s };
                square += own * own;
            }
        }
        let would = (1.5 * square).sqrt();
        if would <= self.points[0][1] {
            return 0.0;
        }
        let (_, holds, work) = self.at(would, 3.0 * elastic.shear());
        let part = holds / would;
        for (i, row) in stress.iter_mut().enumerate() {
            for (j, s) in row.iter_mut().enumerate() {
                let own = if i == j { mean } else { 0.0 };
                *s = own + part * (*s - own);
            }
        }
        work
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OF: Elastic = Elastic {
        young: 210_000.0,
        poisson: 0.3,
    };

    /// A wide strip 20 mm high between held sides that are pulled 0.2 mm
    /// apart, without strain along it: plastic strain 0.00558879, stress
    /// 1924.1184 MPa, and the work of a half of it, half empty, is
    /// J = 206.3838 N/mm. Pulled by a tenth of that it stays elastic.
    #[test]
    fn a_strip_that_is_pulled_apart_stores_its_work() {
        let curve = Yields::new(vec![[0.0, 250.0], [1.0, 2250.0]]).unwrap();
        let energy = |apart: f64| {
            let mut slopes = [[0.0; 3]; 3];
            slopes[1][1] = apart / 20.0;
            let mut stress = OF.stress(&slopes, 0.0);
            let lost = curve.give(&mut stress, &OF);
            let trace = stress[0][0] + stress[1][1] + stress[2][2];
            let own = |s: f64| s * (s * (1.0 + OF.poisson) - OF.poisson * trace) / OF.young;
            let kept: f64 = (0..3).map(|i| 0.5 * own(stress[i][i])).sum();
            (20.0 * (kept + lost), stress[1][1])
        };
        let (j, stress) = energy(0.2);
        assert!((j - 206.3838).abs() < 1e-3, "{j}");
        assert!((stress - 1924.1184).abs() < 1e-3, "{stress}");
        assert!((energy(0.02).0 - 2.826923).abs() < 1e-5);
    }

    #[test]
    fn a_curve_of_several_points_is_followed_from_one_to_the_next() {
        let curve = Yields::new(vec![[0.0, 200.0], [0.01, 300.0], [0.03, 340.0]]).unwrap();
        for p in [0.004, 0.02, 0.5] {
            let y: f64 = match p {
                p if p < 0.01 => 200.0 + 1e4 * p,
                p if p < 0.03 => 300.0 + 2e3 * (p - 0.01),
                _ => 340.0,
            };
            let (found, stress, work) = curve.at(y + 1e5 * p, 1e5);
            assert!((found - p).abs() < 1e-12 && (stress - y).abs() < 1e-9);
            let n = 100_000;
            let of = |p: f64| match p {
                p if p < 0.01 => 200.0 + 1e4 * p,
                p if p < 0.03 => 300.0 + 2e3 * (p - 0.01),
                _ => 340.0,
            };
            let step = p / f64::from(n);
            let sum: f64 = (0..n).map(|i| of((f64::from(i) + 0.5) * step) * step).sum();
            assert!((work / sum - 1.0).abs() < 1e-5, "{work} for {sum}");
        }
        assert!(Yields::new(vec![[0.1, 200.0]]).is_err());
        assert!(Yields::new(vec![[0.0, 200.0], [0.1, 100.0]]).is_err());
    }
}
