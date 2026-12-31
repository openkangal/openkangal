// SPDX-License-Identifier: AGPL-3.0-or-later
//! Soot by two numbers, its mass and how many particles there are, which come of acetylene
//! and benzene, grow with acetylene and burn off with oxygen and hydroxyl: equations 8 to 18
//! and table 3 of the paper on soot in flames of methane and propane at eprints.whiterose.ac.uk/7917,
//! which takes them from Leung and others and from Lindstedt. Fitted to flames of light fuels
//! near 1 atm: a trend elsewhere. The soot is so little that what it takes of the gas is not
//! taken off.
//!
//! How fast the particles join is worked out here: hard balls of one size that fly as a gas
//! does and stay together where they meet. Real ones pull at each other and join up to some
//! times faster.

use super::{Run, Scheme};
use std::f64::consts::PI;

/// kg/m³
pub const SOOT_DENSITY: f64 = 1800.0;
/// kg/kmol of carbon.
const CARBON: f64 = 12.011;
/// 1/kmol
const PARTICLES: f64 = 6.022e26;
/// Atoms of carbon in the smallest particle.
const FEWEST: f64 = 60.0;
/// J/K
const BOLTZMANN: f64 = 1.38e-23;

/// What a m³ of gas holds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Soot {
    /// kg/m³
    pub mass: f64,
    /// 1/m³
    pub number: f64,
}

/// kmol/m³ of what makes and burns it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Food {
    pub acetylene: f64,
    pub benzene: f64,
    pub oxygen: f64,
    pub hydroxyl: f64,
}

/// Rates in a m³, kg/s but for the number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sources {
    pub born: f64,
    /// 1/(m³ s)
    pub number_born: f64,
    pub grows: f64,
    pub burns: f64,
    /// Particles lost by joining, 1/(m³ s).
    pub joins: f64,
}

impl Soot {
    /// The mean diameter, m.
    pub fn across(&self) -> f64 {
        match self.number > 0.0 {
            true => (6.0 * self.mass.max(0.0) / (PI * SOOT_DENSITY * self.number)).cbrt(),
            false => 0.0,
        }
    }

    /// m² in a m³.
    pub(super) fn surface(&self) -> f64 {
        PI * self.across().powi(2) * self.number
    }

    /// Of the room.
    pub fn share(&self) -> f64 {
        self.mass / SOOT_DENSITY
    }
}

pub(super) fn sources(s: &Soot, food: &Food, t: f64) -> Sources {
    let k = |factor: f64, power: f64, cold: f64| factor * t.powf(power) * (-cold / t).exp();
    let seeds = 2.0 * k(1e4, 0.0, 21_000.0) * food.acetylene
        + 6.0 * k(0.75e5, 0.0, 21_000.0) * food.benzene;
    let surface = s.surface();
    Sources {
        born: seeds * CARBON,
        number_born: seeds * PARTICLES / FEWEST,
        grows: 2.0 * k(0.75e3, 0.0, 12_100.0) * surface * food.acetylene * CARBON,
        burns: (k(7.15e2, 0.5, 19_680.0) * food.oxygen + k(0.36, 0.5, 0.0) * food.hydroxyl)
            * surface
            * CARBON,
        joins: joins(s, t),
    }
}

/// Half of all meetings each take a particle away: pi d² times the mean speed between two,
/// sqrt(16 kT / (pi m)).
fn joins(s: &Soot, t: f64) -> f64 {
    2.0 * s.across().sqrt() * (6.0 * BOLTZMANN * t / SOOT_DENSITY).sqrt() * s.number.powi(2)
}

/// `s` after `time` s in gas that stays as it is. Losses count with what is left at the end of
/// a step, so that neither number falls below nothing.
pub(super) fn after(mut s: Soot, food: &Food, t: f64, time: f64) -> Soot {
    /// No step changes a number by a larger part.
    const PART: f64 = 0.02;
    const MOST: usize = 2000;
    let mut left = time;
    for _ in 0..MOST {
        if left <= 0.0 {
            break;
        }
        let r = sources(&s, food, t);
        let pace = |gain: f64, loss: f64, has: f64| match has > 0.0 {
            true => (gain + loss) / has,
            false => 0.0,
        };
        let fast =
            pace(r.born + r.grows, r.burns, s.mass).max(pace(r.number_born, r.joins, s.number));
        // Where there is none yet, begin with a small part of the time.
        let step = match fast > 0.0 {
            true => PART / fast,
            false => 1e-3 * time,
        };
        // A pace that stands far above what is left would never end.
        let step = step.max(1e-3 * time).min(left);
        let gone = |loss: f64, has: f64| if has > 0.0 { loss / has } else { 0.0 };
        s = Soot {
            mass: (s.mass + step * (r.born + r.grows)) / (1.0 + step * gone(r.burns, s.mass)),
            number: (s.number + step * r.number_born) / (1.0 + step * gone(r.joins, s.number)),
        };
        left -= step;
    }
    s
}

/// The soot at each moment of `run`; `None`: the scheme knows neither acetylene nor benzene.
pub fn soot_along(scheme: &Scheme, run: &Run) -> Option<Vec<Soot>> {
    let acetylene = scheme.find("C2H2");
    let benzene = scheme.find("C6H6").or_else(|| scheme.find("A1"));
    if acetylene.is_none() && benzene.is_none() {
        return None;
    }
    let [oxygen, hydroxyl] = ["O2", "OH"].map(|name| scheme.find(name));
    let mut now = Soot::default();
    let mut out = Vec::with_capacity(run.course.len());
    out.push(now);
    for w in run.course.windows(2) {
        let to = &w[1];
        let held = |i: Option<usize>| i.map_or(0.0, |i| 1e-3 * to.lot.mol[i].max(0.0) / to.volume);
        let food = Food {
            acetylene: held(acetylene),
            benzene: held(benzene),
            oxygen: held(oxygen),
            hydroxyl: held(hydroxyl),
        };
        // The gas swells and takes it along.
        let thins = w[0].volume / to.volume;
        let thin = Soot {
            mass: now.mass * thins,
            number: now.number * thins,
        };
        now = after(thin, &food, to.lot.temperature, to.time - w[0].time);
        out.push(now);
    }
    Some(out)
}
