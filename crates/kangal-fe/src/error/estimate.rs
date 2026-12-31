// SPDX-License-Identifier: AGPL-3.0-or-later
//! The error estimate: the energy of the difference between the recovered
//! and the raw flux, per element and overall.
//!
//! Design: `docs/design/error-estimate.md`.

use super::shape::{gradients, rule, sample_weights, shape};
use super::{
    element_size, recover_flux, tet_block, EstimateError, Flux, Recovered, MAX_COMPONENTS,
};
use kangal_field::{ElementType, Mesh};

/// The estimated error of a solution.
#[derive(Clone, Debug)]
pub struct ErrorEstimate {
    /// Error of each element in the energy norm (the square root of twice
    /// the energy of the difference).
    pub element_error: Vec<f64>,
    /// Mean edge length of each element.
    pub element_size: Vec<f64>,
    /// Error of the whole model in the energy norm.
    pub error: f64,
    /// Energy norm of the solution itself.
    pub norm: f64,
    /// Order in the element size at which a smooth solution improves:
    /// 1 for linear, 2 for parabolic elements.
    pub order: usize,
    /// Of tetrahedra only.
    pub recovered: Option<Recovered>,
}

impl ErrorEstimate {
    /// The error in percent of the energy norm of the corrected solution;
    /// zero when nothing is loaded.
    pub fn percent(&self) -> f64 {
        let total = self.total();
        if total > 0.0 {
            100.0 * self.error / total
        } else {
            0.0
        }
    }

    /// Energy norm of the corrected solution.
    pub(super) fn total(&self) -> f64 {
        self.norm.hypot(self.error)
    }

    /// The error of an element in percent of the same norm as
    /// [`ErrorEstimate::percent`]; the squares add up to its square.
    pub fn element_percent(&self, e: usize) -> f64 {
        let total = self.total();
        if total > 0.0 {
            100.0 * self.element_error[e] / total
        } else {
            0.0
        }
    }
}

/// Estimate the error of a raw flux.
///
/// `regions` names the material region of each element (empty: one region).
/// `dual` gives the energy density a flux carries in an element, for example
/// [`super::stress_energy`], or `|q|^2 / k` for a heat flux.
pub fn estimate(
    mesh: &Mesh,
    flux: &Flux,
    regions: &[u32],
    dual: impl Fn(usize, &[f64]) -> f64,
    stop: &dyn Fn() -> bool,
) -> Result<ErrorEstimate, EstimateError> {
    let recovered = recover_flux(mesh, flux, regions, stop)?;
    let block = tet_block(mesh)?;
    let c = flux.components();
    let points: Vec<_> = rule()
        .into_iter()
        .map(|(l, w)| {
            (
                l,
                w / 6.0,
                shape(block.ty, l),
                sample_weights(flux.points(), l),
            )
        })
        .collect();
    let mut element_error = Vec::with_capacity(block.len());
    let mut element_sizes = Vec::with_capacity(block.len());
    let (mut error, mut energy) = (0.0, 0.0);
    for e in 0..block.len() {
        if e % 1024 == 0 && stop() {
            return Err(EstimateError::Stopped);
        }
        let conn = block.element(e);
        let mut own = 0.0;
        for (l, w, n, weights) in &points {
            let (_, det) =
                gradients(block.ty, &mesh.nodes, conn, *l).ok_or(EstimateError::BadElement(e))?;
            let mut raw = [0.0; MAX_COMPONENTS];
            for (k, w) in weights.iter().enumerate().take(flux.points()) {
                for (r, v) in raw.iter_mut().zip(flux.at(e, k)) {
                    *r += w * v;
                }
            }
            let mut difference = recovered.inside(e, n);
            for (d, r) in difference.iter_mut().zip(raw) {
                *d -= r;
            }
            own += w * det * dual(e, &difference[..c]);
            energy += w * det * dual(e, &raw[..c]);
        }
        if !own.is_finite() || own < 0.0 || !energy.is_finite() {
            return Err(EstimateError::NotFinite(e));
        }
        error += own;
        element_error.push(own.sqrt());
        element_sizes.push(element_size(&mesh.nodes, conn));
    }
    Ok(ErrorEstimate {
        element_error,
        element_size: element_sizes,
        error: error.sqrt(),
        norm: energy.sqrt(),
        order: if block.ty == ElementType::Tet4 { 1 } else { 2 },
        recovered: Some(recovered),
    })
}
