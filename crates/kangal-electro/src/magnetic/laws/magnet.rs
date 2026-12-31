// SPDX-License-Identifier: AGPL-3.0-or-later
//! A magnet along its magnetisation: a line that bends down at its knee, and
//! the line back on which it runs after a field was too strong for it. How it
//! was weakened is one number for each element: what is left of its remanence.

use super::{even, unit, Answer};
use crate::{ElectroError, MU_0};
use kangal_field::vec3::{add, dot, V3};

const ROUNDS: usize = 200;
/// A magnet that lost this part of its remanence is beyond its knee.
const AT_THE_KNEE: f64 = 0.1;

/// `B(H) = Br + μ0 μ H - D g(u)`, `u = -(H + Hc) / s`. `g` is `exp(u)` up to
/// the coercivity `Hc`, where nothing is left of the polarisation; beyond it
/// goes on straight until the magnet is turned round, and is level then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MagnetCurve {
    /// V·s/mm².
    remanence: f64,
    /// A/mm, of the polarisation.
    coercivity: f64,
    pub(super) permeability: f64,
    /// How wide the bend is, A/mm.
    bend: f64,
}

/// `g` and its slope.
fn bent(u: f64, most: f64) -> [f64; 2] {
    match u {
        u if u <= 0.0 => [u.exp(), u.exp()],
        u if 1.0 + u < most => [1.0 + u, 1.0],
        _ => [most, 0.0],
    }
}

/// `∫ g du` from far below.
fn summed(u: f64, most: f64) -> f64 {
    let level = most - 1.0;
    match u {
        u if u <= 0.0 => u.exp(),
        u if u < level => 1.0 + u + 0.5 * u * u,
        _ => 1.0 + level + 0.5 * level * level + most * (u - level),
    }
}

impl MagnetCurve {
    /// `bend`: the width of the knee as a part of the coercivity.
    pub fn new(
        remanence: f64,
        coercivity: f64,
        permeability: f64,
        bend: f64,
    ) -> Result<MagnetCurve, ElectroError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        let own = MagnetCurve {
            remanence,
            coercivity,
            permeability,
            bend: bend * coercivity,
        };
        let all = [remanence, coercivity, permeability, bend];
        match all.into_iter().all(good) && good(own.lost_at_coercivity()) {
            true => Ok(own),
            false => Err(ElectroError::BadValue(
                "the remanence, coercivity and permeability of a magnet".into(),
            )),
        }
    }

    /// `D`.
    fn lost_at_coercivity(&self) -> f64 {
        self.remanence - (self.permeability - 1.0) * MU_0 * self.coercivity
    }

    /// `g` where the magnet is turned round.
    fn most(&self) -> f64 {
        2.0 * self.remanence / self.lost_at_coercivity()
    }

    fn level(&self) -> f64 {
        MU_0 * self.permeability
    }

    fn u(&self, h: f64) -> f64 {
        -(h + self.coercivity) / self.bend
    }

    /// What a line back from `h` keeps of the remanence, V·s/mm².
    fn kept(&self, h: f64) -> f64 {
        self.remanence - self.lost_at_coercivity() * bent(self.u(h), self.most())[0]
    }

    /// Where the line back with `share` of the remanence leaves the curve,
    /// A/mm; endless for a magnet that has not been weakened.
    fn low(&self, share: f64) -> f64 {
        let g = self.remanence * (1.0 - share) / self.lost_at_coercivity();
        if !(g > 0.0) {
            return f64::INFINITY;
        }
        let g = g.min(self.most());
        let u = if g <= 1.0 { g.ln() } else { g - 1.0 };
        -self.coercivity - self.bend * u
    }

    /// `dH`-integral of the flux density along the way of a magnet with
    /// `share`, up to a constant.
    fn area(&self, h: f64, low: f64, share: f64) -> f64 {
        let on_curve = |h: f64| {
            let bend = self.lost_at_coercivity() * self.bend * summed(self.u(h), self.most());
            self.remanence * h + 0.5 * self.level() * h * h + bend
        };
        if h <= low {
            return on_curve(h);
        }
        let line = self.remanence * share * (h - low);
        on_curve(low) + line + 0.5 * self.level() * (h * h - low * low)
    }

    /// Field, slope `dH/dB` and energy (from where the field is 0) at a flux
    /// density along the magnetisation.
    fn along(&self, b: f64, share: f64) -> [f64; 3] {
        let (low, level) = (self.low(share), self.level());
        let on_line = (b - self.remanence * share) / level;
        let [h, rise] = if on_line >= low {
            [on_line, level]
        } else {
            self.on_curve(b, low)
        };
        let energy = h * b - (self.area(h, low, share) - self.area(0.0, low, share));
        [h, 1.0 / rise, energy]
    }

    /// The field on the curve below `low`, and `dB/dH` there.
    fn on_curve(&self, b: f64, low: f64) -> [f64; 2] {
        let (d, level) = (self.lost_at_coercivity(), self.level());
        let mut from = (b - self.remanence) / level;
        let mut to = f64::min((b + self.remanence) / level, low);
        let mut h = from;
        let mut rise = level;
        for _ in 0..ROUNDS {
            let [g, slope] = bent(self.u(h), self.most());
            rise = level + d * slope / self.bend;
            let over = self.remanence + level * h - d * g - b;
            if over > 0.0 {
                to = h;
            } else {
                from = h;
            }
            if over.abs() <= 1e-15 * self.remanence || to - from <= 1e-14 * self.coercivity {
                break;
            }
            let next = h - over / rise;
            h = match next > from && next < to {
                true => next,
                false => 0.5 * (from + to),
            };
        }
        [h, rise]
    }

    /// `way`: that of the remanence, of length 1; none on the axis of one
    /// that points away from it.
    pub(in crate::magnetic) fn answer(&self, b: V3, kept: V3, share: f64) -> Answer {
        let across = 1.0 / self.level();
        let mut slope = even(across);
        let Some(way) = unit(kept) else {
            return super::straight(&slope, b);
        };
        let own = dot(b, way);
        let [h, steep, energy] = self.along(own, share);
        super::add_product(&mut slope, steep - across, way, way);
        let mut field = b.map(|v| across * v);
        add(&mut field, h - across * own, way);
        let beside = (dot(b, b) - own * own).max(0.0);
        Answer {
            h: field,
            slope,
            energy: energy + 0.5 * across * beside,
        }
    }

    /// What is left of the remanence, as a part of it, when a magnet that had
    /// `share` was in the field `h` along it.
    pub fn share_after(&self, h: f64, share: f64) -> f64 {
        share.min(self.kept(h) / self.remanence)
    }

    /// Is a magnet with `share` beyond its knee?
    pub fn is_beyond(share: f64) -> bool {
        share < 1.0 - AT_THE_KNEE
    }

    /// The field at which the knee is reached, A/mm; below 0.
    pub fn knee(&self) -> f64 {
        self.low(1.0 - AT_THE_KNEE)
    }
}
