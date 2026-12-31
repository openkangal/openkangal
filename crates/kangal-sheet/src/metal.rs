// SPDX-License-Identifier: AGPL-3.0-or-later
//! The metal of a sheet: elastic values, how it hardens and how it yields.

use crate::{SheetError, YieldLaw};

#[derive(Clone, Debug, PartialEq)]
pub struct Metal {
    /// MPa.
    pub young: f64,
    pub poisson: f64,
    /// t/mm³.
    pub density: f64,
    /// `[plastic strain, true stress in MPa]` in the rolling direction, both
    /// rising, the first at strain 0. Beyond the last point the stress stays.
    pub curve: Vec<[f64; 2]>,
    pub yields: YieldLaw,
}

impl Metal {
    pub fn check(&self) -> Result<(), SheetError> {
        let above = |v: f64| v.is_finite() && v > 0.0;
        if !above(self.young) || !above(self.density) || !(0.0..0.5).contains(&self.poisson) {
            return Err(SheetError::new(
                "the metal needs Young's modulus, Poisson's ratio and its density",
            ));
        }
        let starts = self
            .curve
            .first()
            .is_some_and(|p| p[0] == 0.0 && above(p[1]));
        let rises = |w: &[[f64; 2]]| w[1][0] > w[0][0] && w[1][1] >= w[0][1];
        if !starts || !self.curve.windows(2).all(rises) {
            return Err(SheetError::new(
                "the hardening curve starts at plastic strain 0 and rises",
            ));
        }
        Ok(())
    }

    /// The yield stress after so much plastic strain, and its slope.
    pub fn stress(&self, plastic: f64) -> (f64, f64) {
        let c = &self.curve;
        let after = c.partition_point(|p| p[0] <= plastic);
        if after == c.len() {
            return (c[c.len() - 1][1], 0.0);
        }
        let (a, b) = (c[after - 1], c[after]);
        let slope = (b[1] - a[1]) / (b[0] - a[0]);
        (a[1] + slope * (plastic - a[0]), slope)
    }

    /// The true strain at which a pulled strip starts to neck: there the
    /// slope of the curve has come down to the stress (Considère). The end of
    /// the curve when it never does.
    pub fn necking(&self) -> f64 {
        let last = self.curve[self.curve.len() - 1][0];
        let mut before = 0.0;
        for w in self.curve.windows(2) {
            let slope = (w[1][1] - w[0][1]) / (w[1][0] - w[0][0]);
            if slope <= w[0][1] {
                return before;
            }
            // Within the piece the stress may come up to the slope.
            let reached = w[0][0] + (slope - w[0][1]) / slope;
            if reached < w[1][0] {
                return reached;
            }
            before = w[1][0];
        }
        last
    }

    /// The same metal, never yielding.
    pub fn elastic(&self) -> Metal {
        Metal {
            curve: vec![[0.0, f64::MAX]],
            ..self.clone()
        }
    }

    /// Stress over strain of a stretched sheet: `[xx, yy; xy]` parts.
    pub fn stiffness(&self) -> [f64; 3] {
        let e = self.young / (1.0 - self.poisson * self.poisson);
        [e, e * self.poisson, 0.5 * e * (1.0 - self.poisson)]
    }
}
