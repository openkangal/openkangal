// SPDX-License-Identifier: AGPL-3.0-or-later
//! The factors of the usual equations: `omega` rules at walls and `epsilon` away from them,
//! with the shear stress limited (Menter, Kuntz & Langtry 2003).

use super::real::Real;
use super::two::{Here, Terms};
use super::BETA_STAR;

const A1: f64 = 0.31;

/// The constants near the wall and away from it.
#[derive(Clone, Copy)]
struct Pair(f64, f64);

impl Pair {
    fn at<N: Real>(self, near: N) -> N {
        near * self.0 + (-near + 1.0) * self.1
    }
}

const SIGMA_K: Pair = Pair(0.85, 1.0);
const SIGMA_OMEGA: Pair = Pair(0.5, 0.856);
const BETA: Pair = Pair(0.075, 0.0828);
const ALPHA: Pair = Pair(5.0 / 9.0, 0.44);
/// `BETA` at the wall.
pub(super) const FILM: f64 = 0.075;

/// 1 in the layer at a wall, 0 far from it (F1).
fn near_wall<N: Real>(h: &Here<N>, cross: N) -> N {
    let (k, omega, y) = (h.k, h.omega, h.away);
    let length = k.sqrt() / (omega * BETA_STAR * y);
    let film = N::of(500.0 * h.nu) / (y * y * omega);
    let far = k * (4.0 * h.density * SIGMA_OMEGA.1) / (cross.at_least(1e-10 * h.density) * y * y);
    length.max(film).min(far).powi(4).tanh()
}

/// 1 in the whole layer, where the shear stress is limited (F2).
fn outer_blend<N: Real>(h: &Here<N>) -> N {
    let (k, omega, y) = (h.k, h.omega, h.away);
    let length = k.sqrt() * 2.0 / (omega * BETA_STAR * y);
    let film = N::of(500.0 * h.nu) / (y * y * omega);
    length.max(film).powi(2).tanh()
}

/// `makes`: W/m³ of k; `bend`: how much of it swirl and bent walls leave.
/// `least`: a cell counts as near a wall at least so far.
pub(super) fn terms<N: Real>(h: &Here<N>, makes: N, bend: f64, least: f64) -> Terms<N> {
    let cross = N::of(2.0 * h.density * SIGMA_OMEGA.1) / h.omega * h.slopes;
    let near = near_wall(h, cross).at_least(least);
    let nu = (h.added / h.density).at_least(1e-30);
    let most = h.sheared * h.density * h.sheared * bend;
    let alpha = ALPHA.at(near);
    Terms {
        sigmas: [SIGMA_K.at(near), SIGMA_OMEGA.at(near)],
        alpha,
        makes_omega: alpha * (makes / nu).min(most),
        beta: BETA.at(near),
        cross: cross * (-near + 1.0),
    }
}

/// The added viscosity, Pa s.
pub(super) fn added<N: Real>(h: &Here<N>) -> N {
    let limiter = h.sheared * outer_blend(h);
    h.k * (h.density * A1) / (h.omega * A1).max(limiter)
}
