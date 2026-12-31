// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the fitted surfaces say of the values.

use crate::random::Random;
use crate::search::Search;

impl Search {
    /// The fitted course of a value over variable `variable`, the others as
    /// in `at`: pairs of the variable and the value. `output` counts the
    /// goals, then the limits.
    pub fn course(
        &self,
        at: &[f64],
        variable: usize,
        output: usize,
        steps: usize,
    ) -> Vec<(f64, f64)> {
        let (Some(surface), Some(v)) = (
            self.surfaces.get(output),
            self.study.variables.get(variable),
        ) else {
            return Vec::new();
        };
        let own = self.study.variables.iter().zip(at);
        let mut parts: Vec<f64> = own.map(|(v, a)| v.part(*a)).collect();
        (0..=steps)
            .map(|n| {
                let part = n as f64 / steps.max(1) as f64;
                parts[variable] = part;
                let at = match v.choices() {
                    Some(_) => v.at(part),
                    None => v.low + part * (v.high - v.low),
                };
                (at, surface.value(&self.study.chosen(&parts)))
            })
            .collect()
    }

    /// How much of the change of a value over the whole ranges each variable
    /// causes by itself, 0 to 1 (first-order shares of the variance,
    /// Sobol 1993, read from the fitted surface).
    pub fn effects(&self, output: usize) -> Vec<f64> {
        const OUTER: usize = 24;
        const INNER: usize = 64;
        let Some(surface) = self.surfaces.get(output) else {
            return Vec::new();
        };
        let dims = self.study.variables.len();
        let mut random = Random::new(self.settings.seed);
        let others: Vec<Vec<f64>> = (0..INNER)
            .map(|_| (0..dims).map(|_| random.part()).collect())
            .collect();
        let variance = |v: &[f64]| {
            let mean = v.iter().sum::<f64>() / v.len() as f64;
            v.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / v.len() as f64
        };
        let mut all = Vec::with_capacity(dims * OUTER * INNER);
        let mut own = Vec::with_capacity(dims);
        for d in 0..dims {
            let means: Vec<f64> = (0..OUTER)
                .map(|n| {
                    let mut sum = 0.0;
                    for p in &others {
                        let mut p = p.clone();
                        p[d] = (n as f64 + 0.5) / OUTER as f64;
                        let v = surface.mean(&self.study.chosen(&p));
                        sum += v;
                        all.push(v);
                    }
                    sum / INNER as f64
                })
                .collect();
            own.push(variance(&means));
        }
        let whole = variance(&all).max(1e-300);
        own.into_iter().map(|v| (v / whole).min(1.0)).collect()
    }
}
