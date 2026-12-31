// SPDX-License-Identifier: AGPL-3.0-or-later
//! Water and steam after IAPWS-IF97: the liquid up to 350 °C and the vapour up to 800 °C,
//! both to 100 MPa. The region round the critical point, between 350 °C and the border of the
//! vapour above 16.5 MPa, is not here.

use super::water_numbers::*;
use super::{Edges, Phase};

/// J/(kg K).
const R: f64 = 461.526;
const MPA: f64 = 1e6;
pub(super) const PRESSURES: [f64; 2] = [611.7, 100.0 * MPA];
pub(super) const TEMPERATURES: [f64; 2] = [273.15, 1073.15];
/// Here the formula of the liquid ends, K; it boils there at this pressure, MPa.
const TOP: f64 = 623.15;
const TOP_PRESSURE: f64 = 16.529_164_3;

/// K at which water boils under `p` MPa.
fn boils_at(p: f64) -> f64 {
    let n = &BOILS;
    let b = p.powf(0.25);
    let e = b * b + n[2] * b + n[5];
    let f = n[0] * b * b + n[3] * b + n[6];
    let g = n[1] * b * b + n[4] * b + n[7];
    let d = 2.0 * g / (-f - (f * f - 4.0 * e * g).sqrt());
    let sum = n[9] + d;
    0.5 * (sum - (sum * sum - 4.0 * (n[8] + n[9] * d)).sqrt())
}

pub(super) fn boils_under(t: f64) -> Option<f64> {
    if !(273.15..=TOP).contains(&t) {
        return None;
    }
    let n = &BOILS;
    let y = t + n[8] / (t - n[9]);
    let a = y * y + n[0] * y + n[1];
    let b = n[2] * y * y + n[3] * y + n[4];
    let c = n[5] * y * y + n[6] * y + n[7];
    let root = 2.0 * c / (-b + (b * b - 4.0 * a * c).sqrt());
    Some(root.powi(4) * MPA)
}

pub(super) fn edges(p: f64) -> Edges {
    let mega = p / MPA;
    let boils = mega <= TOP_PRESSURE;
    let [below, above] = match boils {
        true => [boils_at(mega); 2],
        false => [
            TOP,
            BORDER[3] + ((mega - BORDER[4]).max(0.0) / BORDER[2]).sqrt(),
        ],
    };
    Edges {
        liquid: phase(p, below, true),
        vapour: phase(p, above, false),
        boils,
    }
}

/// The dimensionless Gibbs energy and its slopes by pressure and temperature.
#[derive(Default)]
struct Gibbs {
    own: f64,
    by_p: f64,
    by_t: f64,
    by_tt: f64,
}

impl Gibbs {
    /// Adds n x^i y^j; the slope of x with the pressure has `sign`.
    fn add(&mut self, (i, j, n): (i32, i32, f64), x: f64, y: f64, sign: f64) {
        let term = n * x.powi(i) * y.powi(j);
        let (i, j) = (f64::from(i), f64::from(j));
        self.own += term;
        self.by_p += sign * i * term / x;
        self.by_t += j * term / y;
        self.by_tt += j * (j - 1.0) * term / (y * y);
    }

    /// At reduced pressure `pi` and temperature `tau`, Pa and K.
    fn phase(&self, p: f64, t: f64, pi: f64, tau: f64) -> Phase {
        Phase {
            temperature: t,
            volume: R * t / p * pi * self.by_p,
            enthalpy: R * t * tau * self.by_t,
            entropy: R * (tau * self.by_t - self.own),
            heat: -R * tau * tau * self.by_tt,
        }
    }
}

/// Liquid or vapour at `p` Pa and `t` K.
pub(super) fn phase(p: f64, t: f64, liquid: bool) -> Phase {
    let mut g = Gibbs::default();
    if liquid {
        let (pi, tau) = (p / (16.53 * MPA), 1386.0 / t);
        for term in &LIQUID {
            g.add(*term, 7.1 - pi, tau - 1.222, -1.0);
        }
        return g.phase(p, t, pi, tau);
    }
    let (pi, tau) = (p / MPA, 540.0 / t);
    for (j, n) in &THIN {
        let term = n * tau.powi(*j);
        let j = f64::from(*j);
        g.own += term;
        g.by_t += j * term / tau;
        g.by_tt += j * (j - 1.0) * term / (tau * tau);
    }
    g.own += pi.ln();
    g.by_p += 1.0 / pi;
    for term in &VAPOUR {
        g.add(*term, pi, tau - 0.5, 1.0);
    }
    g.phase(p, t, pi, tau)
}

/// Viscosity, Pa s, and conduction of heat, W/(m K), without the rise of the latter close to
/// the critical point.
pub(super) fn moves(at: &Phase) -> [f64; 2] {
    let t = at.temperature.clamp(273.15, 1173.15) / 647.096;
    let d = 1.0 / (322.0 * at.volume);
    let (warm, dense) = (1.0 / t - 1.0, d - 1.0);
    let thin = |all: &[f64]| -> f64 {
        let sum: f64 = (all.iter().zip(0..)).map(|(n, i)| n / t.powi(i)).sum();
        t.sqrt() / sum
    };
    let more: f64 = THICKER
        .iter()
        .map(|(i, j, n)| n * warm.powi(*i) * dense.powi(*j))
        .sum();
    let viscosity = 1e-4 * thin(&THICK) * (d * more).exp();
    let mut leads = 0.0;
    for (row, i) in LEADS_MORE.iter().zip(0..) {
        let own: f64 = (row.iter().zip(0..)).map(|(n, j)| n * dense.powi(j)).sum();
        leads += warm.powi(i) * own;
    }
    [viscosity, 1e-3 * thin(&LEADS) * (d * leads).exp()]
}

/// IAPWS R1-76(2014).
pub(super) fn tension(t: f64) -> f64 {
    let far = (1.0 - t / 647.096).max(0.0);
    0.2358 * far.powf(1.256) * (1.0 - 0.625 * far)
}
