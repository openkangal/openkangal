// SPDX-License-Identifier: AGPL-3.0-or-later
//! The eddies a grain meets on its way: chance that remembers itself for as
//! long as an eddy lasts (docs/design/flow-case.md, "Grains that feel eddies").
//!
//! A. D. Gosman, E. Ioannides, Aspects of computer simulation of
//! liquid-fuelled combustors, Journal of Energy 7 (1983): how long eddies last.
//! D. J. Thomson, Criteria for the selection of stochastic models of particle
//! trajectories in turbulent flows, Journal of Fluid Mechanics 180 (1987): the
//! drift without which grains gather where the flow is calm.

use super::super::near::Near;
use crate::{Flow, Mesh};
use glam::DVec3;

/// An eddy is remembered for this part of `k / ε`. Published models have up to
/// 0.30: a catch is to be compared for both ([`Eddies::remembered`]).
pub const MEMORY: f64 = 0.15;
/// `ε = 0.09 k ω`.
const DISSIPATES: f64 = 0.09;

/// Numbers that look like chance but are the same in every run: each grain has
/// its own row of them, so that neither threads nor other grains change it.
/// G. L. Steele, D. Lea, C. H. Flood, Fast splittable pseudorandom number
/// generators, OOPSLA 2014.
#[derive(Clone, Debug)]
pub struct Chance(u64);

impl Chance {
    /// The row of grain `number`.
    pub fn of(seed: u64, number: u64) -> Chance {
        let mut own = Chance(seed);
        own.0 = own.next() ^ number.wrapping_mul(0xD1B5_4A32_D192_ED03);
        own.next();
        own
    }

    pub(super) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Above 0, up to 1.
    pub(crate) fn part(&mut self) -> f64 {
        ((self.next() >> 11) + 1) as f64 / (1u64 << 53) as f64
    }

    /// Two of a normal spread about 0 with a deviation of 1 (G. E. P. Box,
    /// M. E. Muller 1958).
    fn pair(&mut self) -> [f64; 2] {
        let far = (-2.0 * self.part().ln()).sqrt();
        let turn = std::f64::consts::TAU * self.part();
        [far * turn.cos(), far * turn.sin()]
    }

    pub(super) fn normal(&mut self) -> DVec3 {
        let ([x, y], [z, _]) = (self.pair(), self.pair());
        DVec3::new(x, y, z)
    }
}

/// How the flow swings in each cell.
pub struct Eddies {
    /// Deviation of each part of the velocity, m/s.
    size: Vec<f64>,
    /// How it grows from place to place, 1/s.
    grows: Vec<DVec3>,
    /// s.
    lasts: Vec<f64>,
}

/// The eddies at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Swings {
    pub size: f64,
    pub grows: DVec3,
    pub lasts: f64,
}

impl Eddies {
    /// None in a flow without turbulence.
    pub fn new(mesh: &Mesh, flow: &Flow) -> Option<Eddies> {
        Eddies::remembered(mesh, flow, MEMORY)
    }

    /// The same, with eddies that last `memory` times `k / ε`.
    pub fn remembered(mesh: &Mesh, flow: &Flow, memory: f64) -> Option<Eddies> {
        let turbulent = flow.turbulence.as_ref()?;
        let size: Vec<f64> = (turbulent.k.iter())
            .map(|k| (2.0 / 3.0 * k.max(0.0)).sqrt())
            .collect();
        let lasts = (turbulent.omega.iter())
            .map(|w| memory / (DISSIPATES * w.max(f64::MIN_POSITIVE)))
            .collect();
        Some(Eddies {
            grows: growth(mesh, &size),
            size,
            lasts,
        })
    }

    pub(super) fn at(&self, near: &Near, p: DVec3) -> Swings {
        let mut out = Swings {
            size: 0.0,
            grows: DVec3::ZERO,
            lasts: 0.0,
        };
        for (c, w) in near.weights(p) {
            let c = c as usize;
            out.size += w * self.size[c];
            out.grows += self.grows[c] * w;
            out.lasts += w * self.lasts[c];
        }
        out
    }
}

/// Slope of a value by cell (Gauss); at a boundary it is taken as in the cell.
fn growth(mesh: &Mesh, of: &[f64]) -> Vec<DVec3> {
    let mut out = vec![DVec3::ZERO; mesh.fluid];
    for f in &mesh.faces {
        let (a, b) = (f.from as usize, f.to as usize);
        let (to_a, to_b) = (f.start.length(), f.end.length());
        let on = (of[a] * to_b + of[b] * to_a) / (to_a + to_b);
        out[a] += f.area * on;
        out[b] -= f.area * on;
    }
    for b in &mesh.bounds {
        out[b.cell as usize] += b.area * of[b.cell as usize];
    }
    for (slope, volume) in out.iter_mut().zip(&mesh.volume) {
        *slope /= *volume;
    }
    out
}

impl Swings {
    /// How long a grain that slips through the fluid at `slip` m/s stays in
    /// one eddy, s: as the swings along its slip and those across it feel it
    /// (G. T. Csanady 1963). Those across change twice as fast.
    pub fn felt(&self, slip: f64) -> [f64; 2] {
        let through = match self.size > 0.0 {
            true => (slip / self.size).powi(2),
            false => 0.0,
        };
        [1.0, 4.0].map(|part| self.lasts / (1.0 + part * through).sqrt())
    }

    /// The swing `now`, over its size here, after `step` s. `slip`: the
    /// velocity by which the fluid leaves the grain behind; `settles`: the
    /// time in which the grain takes up the speed of the fluid, s. It gets the
    /// part of the drift by which it follows (T. L. Bocksell, E. Loth 2006).
    pub fn next(
        &self,
        now: DVec3,
        step: f64,
        slip: DVec3,
        settles: f64,
        chance: &mut Chance,
    ) -> DVec3 {
        let new = chance.normal();
        let felt = self.felt(slip.length());
        let way = slip.normalize_or_zero();
        let along = |v: DVec3| way * v.dot(way);
        let part = |lasts: f64, now: DVec3, grows: DVec3, new: DVec3| {
            if lasts <= 0.0 {
                return new;
            }
            let kept = (-step / lasts).exp();
            let follows = 1.0 / (1.0 + settles / lasts);
            let drift = grows * (follows * lasts * (1.0 - kept));
            now * kept + drift + new * (1.0 - kept * kept).sqrt()
        };
        let one = part(felt[0], along(now), along(self.grows), along(new));
        let rest = |v: DVec3| v - along(v);
        one + part(felt[1], rest(now), rest(self.grows), rest(new))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many of 20 000 grains are in each quarter between two walls after
    /// a long time, when they began evenly spread and the eddies are four
    /// times as large in the middle.
    fn quarters(with_drift: bool) -> [f64; 4] {
        const PI: f64 = std::f64::consts::PI;
        const GRAINS: u64 = 20_000;
        let drift = if with_drift { 1.0 } else { 0.0 };
        let mut out = [0.0; 4];
        for g in 0..GRAINS {
            let mut chance = Chance::of(7, g);
            let mut y = (g as f64 + 0.5) / GRAINS as f64;
            let mut now = chance.normal();
            for _ in 0..600 {
                let here = Swings {
                    size: 0.25 + 0.75 * (PI * y).sin(),
                    grows: DVec3::Y * 0.75 * PI * (PI * y).cos() * drift,
                    lasts: 0.1,
                };
                now = here.next(now, 0.01, DVec3::ZERO, 0.0, &mut chance);
                y += 0.01 * now.y * here.size;
                if y < 0.0 || y > 1.0 {
                    y = if y < 0.0 { -y } else { 2.0 - y };
                    now.y = -now.y;
                }
            }
            out[((4.0 * y) as usize).min(3)] += 1.0 / GRAINS as f64;
        }
        out
    }

    /// Thomson's measure of a model: what is spread evenly stays so, however
    /// uneven the eddies are. Without the drift it gathers at the walls.
    #[test]
    fn an_even_share_stays_even() {
        for share in quarters(true) {
            assert!((share - 0.25).abs() < 0.012, "{share}");
        }
        let gathers = quarters(false);
        assert!(gathers[0] > 0.29 && gathers[3] > 0.29, "{gathers:?}");
    }

    /// A grain that falls through eddies of 1 m/s at √2 m/s feels them for
    /// `1/√3` of their time along its fall and for a third across it, and
    /// swings stay as large as they are.
    #[test]
    fn a_falling_grain_leaves_its_eddies() {
        let here = Swings {
            size: 1.0,
            grows: DVec3::ZERO,
            lasts: 1.0,
        };
        let slip = DVec3::Z * 2f64.sqrt();
        let felt = here.felt(slip.length());
        assert!((felt[0] - 3f64.sqrt().recip()).abs() < 1e-12);
        assert!((felt[1] - 1.0 / 3.0).abs() < 1e-12);
        let mut chance = Chance::of(3, 1);
        let (mut now, mut size) = (DVec3::ZERO, DVec3::ZERO);
        let (mut like, n) = (DVec3::ZERO, 200_000);
        for _ in 0..n {
            let next = here.next(now, 0.1, slip, 0.0, &mut chance);
            size += next * next;
            like += now * next;
            now = next;
        }
        for (i, lasts) in [(0, felt[1]), (1, felt[1]), (2, felt[0])] {
            assert!((size[i] / f64::from(n) - 1.0).abs() < 0.04, "{size}");
            let kept = (-0.1 / lasts).exp();
            assert!((like[i] / size[i] - kept).abs() < 0.01, "{i}: {like}");
        }
    }

    #[test]
    fn chance_is_normal_and_belongs_to_the_grain() {
        let mut chance = Chance::of(1, 5);
        let all: Vec<f64> = (0..40_000).flat_map(|_| chance.pair()).collect();
        let n = all.len() as f64;
        let mean = all.iter().sum::<f64>() / n;
        let square = all.iter().map(|v| v * v).sum::<f64>() / n;
        assert!(
            mean.abs() < 0.015 && (square - 1.0).abs() < 0.02,
            "{mean} {square}"
        );
        assert_eq!(Chance::of(1, 5).normal(), Chance::of(1, 5).normal());
        assert_ne!(Chance::of(1, 5).normal(), Chance::of(1, 6).normal());
        assert_ne!(Chance::of(1, 5).normal(), Chance::of(2, 5).normal());
    }

    #[test]
    fn a_slope_over_the_cells() {
        let mesh = crate::blocks([10, 10, 10], [false; 3], |p| p);
        let size: Vec<f64> = mesh.centre.iter().map(|c| 1.0 + 2.0 * c.y).collect();
        let slopes = growth(&mesh, &size);
        for (c, slope) in mesh.centre.iter().zip(&slopes) {
            if (0.1..0.9).contains(&c.y) {
                assert!((*slope - DVec3::Y * 2.0).length() < 1e-9, "{slope}");
            }
        }
    }
}
