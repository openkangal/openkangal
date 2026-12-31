// SPDX-License-Identifier: AGPL-3.0-or-later
//! The heat thrown to and fro. With `K` the exchange areas, `A` those of the
//! patches, `ε` what they send out of a black body's heat and `ρ = 1 - ε`
//! what they throw back, the heat `g` that arrives is
//! `g = K (e + ρ g / A) + s`, where `e` is sent out by each mm² and `s`
//! comes from the surroundings. With `g = A G` and `H = √ρ G` the equations
//! for `H` are symmetric and positive.

use crate::error::HeatError;
use kangal_linsolve::{dense_product, DenseCholesky};
use std::rc::Rc;

pub(crate) struct Exchange {
    /// By rows; symmetric.
    areas: Rc<Vec<f64>>,
    own: Rc<Vec<f64>>,
    pub emissivity: Vec<f64>,
    /// `√ρ`
    back: Vec<f64>,
    /// `A - √ρ K √ρ`; `None` when nothing is thrown back.
    factor: Option<DenseCholesky>,
}

impl Exchange {
    pub fn new(
        areas: &Rc<Vec<f64>>,
        own: &Rc<Vec<f64>>,
        emissivity: Vec<f64>,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Exchange, HeatError> {
        let n = own.len();
        let back: Vec<f64> = emissivity
            .iter()
            .map(|e| (1.0 - e).max(0.0).sqrt())
            .collect();
        let mirrors = back.iter().any(|b| *b > 0.0);
        let factor = mirrors.then(|| {
            let mut a = vec![0.0; n * n];
            for i in 0..n {
                for j in 0..n {
                    a[i * n + j] = -back[i] * back[j] * areas[i * n + j];
                }
                a[i * n + i] += own[i];
            }
            DenseCholesky::factor(a, n, stopped)
        });
        Ok(Exchange {
            areas: Rc::clone(areas),
            own: Rc::clone(own),
            emissivity,
            back,
            factor: factor.transpose()?,
        })
    }

    /// The heat (mW) that arrives at each patch when the patches send out
    /// `sent` (mW) and `outside` (mW) comes from the surroundings.
    pub fn arriving(&self, sent: &[f64], outside: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; sent.len()];
        let per_area: Vec<f64> = sent
            .iter()
            .zip(self.own.iter())
            .map(|(s, a)| s / a)
            .collect();
        dense_product(&self.areas, &per_area, &mut out);
        out.iter_mut().zip(outside).for_each(|(o, s)| *o += s);
        let Some(factor) = &self.factor else {
            return out;
        };
        let mut h: Vec<f64> = out.iter().zip(&self.back).map(|(o, b)| o * b).collect();
        factor.solve(&mut h);
        h.iter_mut().zip(&self.back).for_each(|(h, b)| *h *= b);
        let mut more = vec![0.0; sent.len()];
        dense_product(&self.areas, &h, &mut more);
        out.iter_mut().zip(more).for_each(|(o, m)| *o += m);
        out
    }
}
