// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat that goes from grain to grain, to walls and to the gas between them
//! (docs/design/bulk-grains-in-depth.md). Through a contact as through a disc
//! on a half space; beside it through the gas of the gap: G. K. Batchelor,
//! R. W. O'Brien, Proc. R. Soc. A 355 (1977), as W. Dai, D. Hanaor, Y. Gan
//! (2018) write it. A grain has one temperature all through.

use crate::error::ParticleError;
use std::f64::consts::PI;

/// The gas between the grains. It stays as warm as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gas {
    /// W/(m K).
    pub conductivity: f64,
    /// What a grain gives to it over its surface, W/(m² K).
    pub exchange: f64,
    /// °C, like all temperatures here.
    pub temperature: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Warm {
    /// By material: W/(m K) and J/(kg K).
    pub conductivity: Vec<f64>,
    pub capacity: Vec<f64>,
    /// By inflow: what comes in has this temperature.
    pub inflows: Vec<f64>,
    /// By wall; `None`: it takes no heat.
    pub walls: Vec<Option<f64>>,
    pub gas: Option<Gas>,
    /// So many times as soft as they are the grains are computed: their
    /// contacts are too wide then.
    pub softer: f64,
    /// When the grains have come to rest the heat alone goes on up to this
    /// time, s; 0: it does not.
    pub until: f64,
}

/// The part of the radius the gas path reaches out to.
const OUT: f64 = 0.5;
/// The least gap, as a part of twice the common radius.
const LEAST: f64 = 1e-3;
/// Gaps wider than this part of it lead no more from grain to grain.
const WIDEST: f64 = 0.1;

/// W/K of a contact of radius `half`, each side a half space.
pub fn through_contact(half: f64, a: f64, b: f64) -> f64 {
    4.0 * half * a * b / (a + b)
}

/// W/K through the gas of a gap; `twice` is 2r with 1/r = 1/r₁ + 1/r₂.
pub fn through_gap(gas: f64, twice: f64, gap: f64) -> f64 {
    let gap = gap.max(LEAST * twice);
    PI * gas * twice * (1.0 + OUT * OUT * twice / gap).ln()
}

impl Warm {
    /// So far from each other two bodies still lead heat, m.
    pub(super) fn reach(&self, twice: f64) -> f64 {
        self.gas.map_or(0.0, |_| WIDEST * twice)
    }

    /// W/K between the materials `a` and `b`, `half` 0 where they do not touch.
    pub(super) fn leads(&self, [a, b]: [usize; 2], half: f64, twice: f64, gap: f64) -> f64 {
        let (a, b) = (self.conductivity[a], self.conductivity[b]);
        let own = through_contact(half / self.softer.cbrt(), a, b);
        let near = self.gas.filter(|_| gap < WIDEST * twice);
        own + near.map_or(0.0, |g| through_gap(g.conductivity, twice, gap))
    }

    pub(super) fn check(
        &self,
        stuffs: usize,
        inflows: usize,
        walls: usize,
    ) -> Result<(), ParticleError> {
        let fits = self.conductivity.len() == stuffs
            && self.capacity.len() == stuffs
            && self.inflows.len() == inflows
            && self.walls.len() == walls;
        let above = |v: &f64| v.is_finite() && *v > 0.0;
        let gas = self.gas.is_none_or(|g| {
            g.conductivity >= 0.0 && g.exchange >= 0.0 && g.temperature.is_finite()
        });
        let good = self.conductivity.iter().chain(&self.capacity).all(above)
            && self
                .inflows
                .iter()
                .chain(self.walls.iter().flatten())
                .all(|t| t.is_finite())
            && self.softer >= 1.0
            && self.until.is_finite();
        match fits && gas && good {
            true => Ok(()),
            false => ParticleError::input("what is said of the heat cannot be used"),
        }
    }
}

/// Ways of heat between grains that stay where they are.
#[derive(Clone, Debug, Default)]
pub struct Paths {
    /// J/K, by grain.
    pub holds: Vec<f64>,
    /// Two grains and W/K.
    pub pairs: Vec<(u32, u32, f64)>,
    /// A grain, what it is led to, and W/K.
    pub ends: Vec<(u32, f64, f64)>,
}

/// A step is this part of the shortest time a grain needs to follow.
pub(super) const CALM: f64 = 0.2;

impl Paths {
    /// Lets the temperatures `t` go on for `time`, s; `go` is told of the part
    /// done and stops it with `false`. Too many steps are not made: then it
    /// says how far it came, s.
    pub fn go_on(&self, t: &mut [f64], time: f64, go: &mut dyn FnMut(f64) -> bool) -> f64 {
        let mut leads = vec![0.0; t.len()];
        for (a, b, h) in &self.pairs {
            leads[*a as usize] += h;
            leads[*b as usize] += h;
        }
        for (a, _, h) in &self.ends {
            leads[*a as usize] += h;
        }
        let fastest = leads.iter().zip(&self.holds).map(|(h, c)| h / c);
        let fastest = fastest.fold(0.0, kangal_field::larger);
        if fastest <= 0.0 {
            return time;
        }
        let steps = (time * fastest / CALM).ceil().max(1.0);
        let dt = time / steps;
        let steps = steps.min(MOST_STEPS) as usize;
        let mut gets = vec![0.0; t.len()];
        for i in 0..steps {
            if i % 256 == 0 && !go(i as f64 / steps as f64) {
                return dt * i as f64;
            }
            gets.fill(0.0);
            for (a, b, h) in &self.pairs {
                let (a, b) = (*a as usize, *b as usize);
                let flow = h * (t[b] - t[a]);
                gets[a] += flow;
                gets[b] -= flow;
            }
            for (a, end, h) in &self.ends {
                gets[*a as usize] += h * (end - t[*a as usize]);
            }
            for ((t, g), c) in t.iter_mut().zip(&gets).zip(&self.holds) {
                *t += g * dt / c;
            }
        }
        dt * steps as f64
    }
}

const MOST_STEPS: f64 = 2e6;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contact_and_a_gap_lead_as_told() {
        assert!((through_contact(5e-5, 45.0, 1.0) / 1.956_522e-4 - 1.0).abs() < 1e-6);
        assert!((through_gap(0.026, 1e-3, 1e-5) / 2.661_259e-4 - 1.0).abs() < 1e-6);
    }

    /// Twenty balls in a row on a warm rod lose heat to cold gas.
    #[test]
    fn a_row_of_balls_is_warm_as_far_as_heat_comes() {
        const N: usize = 20;
        let (h, loss) = (1e-4, 2e-6);
        let mut ends = vec![(0u32, 1.0, h)];
        ends.extend((0..N as u32).map(|i| (i, 0.0, loss)));
        let row = Paths {
            holds: vec![0.008_88; N],
            pairs: (1..N as u32).map(|i| (i - 1, i, h)).collect(),
            ends,
        };
        let mut t = vec![0.0; N];
        let time = row.go_on(&mut t, 8e4, &mut |_| true);
        assert!((time - 8e4).abs() < 1e-6);
        let sum = 1.0 + 0.5 * loss / h;
        let r = sum - (sum * sum - 1.0).sqrt();
        for i in 1..=N as i32 {
            let want = (r.powi(i) + r.powi(41 - i)) / (1.0 + r.powi(41));
            assert!((t[i as usize - 1] - want).abs() < 1e-6, "ball {i}");
        }
        assert!((t[0] - 0.869_087).abs() < 1e-6 && (t[19] - 0.110_347).abs() < 1e-6);
    }
}
