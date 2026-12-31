// SPDX-License-Identifier: AGPL-3.0-or-later
//! The factors of the equations of `k` and `omega` that can be tuned to measurements (Menter,
//! Matyushenko & Lechner, as the turbulence modeling resource prints them). None of the four
//! moves the logarithmic layer: for that `sigma` has to stand blended in the factor of what is
//! made of `omega`, cell by cell.

use super::real::Real;
use super::two::{Here, Terms};
use super::{BETA_STAR, KAPPA, SHEARED};
use crate::Tuning;

/// The part of `omega` that dies away with itself.
pub(super) const FILM: f64 = 0.083;
const SIGMA: f64 = 1.17;
/// Shear times `k / omega` over what the added viscosity may be, at most.
const LIMIT: f64 = 1.732_050_807_568_877_2;

/// 1 in the layer at a wall, 0 outside.
fn in_layer<N: Real>(h: &Here<N>) -> N {
    let length = h.k.max(h.omega * h.nu).sqrt() / (h.omega * BETA_STAR);
    (length * 2.0 / h.away).powi(4).tanh()
}

/// What of `omega` dies away, over what does in an even layer.
fn dies<N: Real>(h: &Here<N>, t: &Tuning, layer: N, film: N) -> N {
    let leaves = film * 0.2454 * t.leaves.powf(-0.803) * (t.leaves - 1.0) * layer + 1.0;
    let least = h.sheared.min(h.spins).min(h.omega) / (h.omega * SHEARED);
    let round = ((((least - 0.9) / 0.15 - 0.5) * 4.0).tanh() + 1.0) * 0.5;
    leaves + ((round - 1.0) * (0.13 * t.jets) + t.mixes) * (-layer + 1.0)
}

pub(super) fn terms<N: Real>(h: &Here<N>, t: &Tuning, makes: N) -> Terms<N> {
    let layer = in_layer(h);
    let sigma_omega = (layer * (t.leaves - 1.0) + 1.0) * SIGMA;
    let sigma_k = layer * (0.25 * (t.leaves - 1.0)) + 1.0;
    // Near the wall the length of the eddies over its distance is small.
    let units = h.k / h.omega / (KAPPA * h.nu);
    let film = N::of(1.0) / ((units / 15.0).powi(2) + 1.0);
    let beta = dies(h, t, layer, film) * FILM;
    let cross = N::of(2.0) / (sigma_omega * h.omega) * h.slopes;
    let part = match cross.v() > 0.0 {
        true => N::of(1.0),
        false => film * -(1.7 + 1.4 * t.wall_heat) + t.wall_heat,
    };
    let alpha = (-(N::of(KAPPA * KAPPA * SHEARED) / sigma_omega) + FILM) / BETA_STAR;
    Terms {
        sigmas: [N::of(1.0) / sigma_k, N::of(1.0) / sigma_omega],
        alpha,
        makes_omega: alpha * makes / (h.added / h.density + 1e-3 * h.nu),
        beta,
        cross: part * h.density * cross,
    }
}

/// The added viscosity, Pa s.
pub(super) fn added<N: Real>(h: &Here<N>) -> N {
    h.k * h.density / h.omega.max(h.sheared * LIMIT)
}
