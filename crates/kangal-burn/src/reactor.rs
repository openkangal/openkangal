// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gas that burns while it stands, and gas that burns while it is stirred: the time
//! until it ignites by itself, and how short it may stay before the flame goes out.

use crate::fuel::burnt_wholly;
use crate::gas::{Gas, HOTTEST};
use crate::rates::{held, reactions, Reaction, Speed, Steps};
use crate::stiff::{After, Course};
use crate::{BurnError, Feed, Mixture};

/// Of a mol of fuel: less is not looked at.
const SMALL: f64 = 1e-9;
const ERROR: f64 = 1e-4;

/// A gas whose reactions go on at constant pressure without heat from outside. What
/// is in it follows from how far each reaction has gone.
struct Burning {
    fed: Mixture,
    enthalpy: f64,
    pressure: f64,
    reactions: Vec<Reaction>,
}

/// A gas that stood and ignited, or did not.
#[derive(Clone, Debug, PartialEq)]
pub struct Ignition {
    /// When it warms fastest, s; `None`: within the time given it does not.
    pub after: Option<f64>,
    /// Time and temperature, s and K.
    pub course: Vec<[f64; 2]>,
}

/// A gas in a vessel so well stirred that all of it is alike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stirred {
    /// Mean time in the vessel, s.
    pub stay: f64,
    /// K
    pub temperature: f64,
    /// Of one mol of fuel and its air.
    pub mixture: Mixture,
    /// Fuel that has burnt, over what was fed.
    pub burnt: f64,
    /// Heat set free in a second and a cubic metre, W/m³.
    pub power: f64,
}

impl Burning {
    fn new(feed: &Feed, pressure: f64, steps: Steps) -> Result<Burning, BurnError> {
        feed.check()?;
        if !(pressure > 0.0 && pressure.is_finite()) {
            return Err(BurnError::BadInput("the pressure"));
        }
        Ok(Burning {
            fed: feed.mixture(),
            enthalpy: feed.enthalpy(),
            pressure,
            reactions: reactions(feed.fuel, steps).ok_or(BurnError::NoRates)?,
        })
    }

    /// What the reactions leave of each gas; a hair below nothing where a step
    /// went too far. `gone`: how far each reaction has gone, mol.
    fn left(&self, gone: &[f64]) -> Mixture {
        let mut out = self.fed;
        for (r, x) in self.reactions.iter().zip(gone) {
            for (g, n) in &r.makes {
                out.mol[*g as usize] += n * x;
            }
        }
        out
    }

    fn mixture(&self, gone: &[f64]) -> Mixture {
        let mut out = self.left(gone);
        out.mol = out.mol.map(|n| n.max(0.0));
        out
    }

    fn temperature(&self, mixture: &Mixture) -> f64 {
        // A trial step may lead outside of the data; the next one leads back.
        let bound = || match self.enthalpy < mixture.enthalpy(1000.0) {
            true => mixture.lowest(),
            false => HOTTEST,
        };
        mixture
            .temperature(self.enthalpy)
            .unwrap_or_else(|_| bound())
    }

    /// mol of each reaction a second, in all of the gas; and its volume, m³.
    fn runs(&self, gone: &[f64]) -> (Vec<f64>, f64) {
        let mixture = self.mixture(gone);
        let t = self.temperature(&mixture);
        let (mut there, all) = held(&mixture, t, self.pressure);
        let volume = mixture.amount() / all;
        // Where a step used up more than there is, the reaction runs back as fast
        // as it would run with so much. Were it to stand still there, its speed
        // would have a kink at nothing, and with more air than the fuel needs and
        // a long stay the steps would creep along it without an end.
        let left = self.left(gone).mol;
        for (c, n) in there.iter_mut().zip(left).filter(|(_, n)| *n < 0.0) {
            *c = -n / volume;
        }
        let speed = |s: &Speed| {
            let is_over = s.orders.iter().any(|(g, _)| left[*g as usize] < 0.0);
            let v = s.at(&there, all, t);
            if is_over {
                -v
            } else {
                v
            }
        };
        let run = |r: &Reaction| (speed(&r.speed) - r.back.as_ref().map_or(0.0, speed)) * volume;
        (self.reactions.iter().map(run).collect(), volume)
    }

    /// How far each reaction goes when all burns that can.
    fn whole(&self, fuel: Gas) -> Vec<f64> {
        let burnt = burnt_wholly(&self.fed);
        let first = (self.fed.get(fuel)).min(
            // All fuel, or as much as the oxygen takes to the first step.
            self.fed.get(Gas::Oxygen) / -self.reactions[0].makes[1].1,
        );
        let mut out = vec![0.999 * first];
        if self.reactions.len() > 1 {
            out.push(0.95 * burnt.get(Gas::CarbonDioxide));
        }
        out
    }
}

/// Fuel and air as they come together stand for `time` s. With one or two steps this
/// tells how pressure and warmth act, not when a real gas ignites: the slow
/// beginnings of its chains are not in them.
pub fn ignition(
    feed: &Feed,
    pressure: f64,
    steps: Steps,
    time: f64,
) -> Result<Ignition, BurnError> {
    if !(time > 0.0 && time.is_finite()) {
        return Err(BurnError::BadInput("the time"));
    }
    let gas = Burning::new(feed, pressure, steps)?;
    let change = |gone: &[f64]| gas.runs(gone).0;
    let start = vec![0.0; gas.reactions.len()];
    let warmth = |gone: &[f64]| gas.temperature(&gas.mixture(gone));
    let first = warmth(&start);
    let mut course = vec![[0.0, first]];
    let mut fastest = (0.0, 0.0);
    let follow = Course {
        change: &change,
        slopes: None,
        small: SMALL,
        error: ERROR,
    };
    follow.follow(&start, time, &mut |at, gone| {
        let t = warmth(gone);
        let last = course[course.len() - 1];
        let rises = (t - last[1]) / (at - last[0]);
        if rises > fastest.0 {
            fastest = (rises, 0.5 * (at + last[0]));
        }
        course.push([at, t]);
        After::Go
    })?;
    let hottest = course
        .iter()
        .map(|c| c[1])
        .fold(first, kangal_field::larger);
    Ok(Ignition {
        after: (hottest > first + 300.0).then_some(fastest.1),
        course,
    })
}

/// Fuel and air pass through a stirred vessel, in which a flame burns already. `None`:
/// it goes out.
pub fn stirred(
    feed: &Feed,
    pressure: f64,
    steps: Steps,
    stay: f64,
) -> Result<Option<Stirred>, BurnError> {
    if !(stay > 0.0 && stay.is_finite()) {
        return Err(BurnError::BadInput("the time in the vessel"));
    }
    let gas = Burning::new(feed, pressure, steps)?;
    settled_in(&gas, feed, stay)
}

fn settled_in(gas: &Burning, feed: &Feed, stay: f64) -> Result<Option<Stirred>, BurnError> {
    let change = |gone: &[f64]| -> Vec<f64> {
        let (runs, _) = gas.runs(gone);
        runs.iter().zip(gone).map(|(r, x)| r - x / stay).collect()
    };
    let follow = Course {
        change: &change,
        slopes: None,
        small: SMALL,
        error: ERROR,
    };
    let fuel = feed.fuel.gas();
    let start = gas.whole(fuel);
    // It stands still when nothing moves by more than a millionth in a stay.
    let end = follow.follow(&start, 1000.0 * stay, &mut |_, gone| {
        let moves = change(gone)
            .iter()
            .map(|c| c.abs())
            .fold(0.0, kangal_field::larger);
        match moves * stay < 1e-6 * start[0] {
            true => After::Stop,
            false => After::Go,
        }
    })?;
    let mixture = gas.mixture(&end);
    let burnt = 1.0 - mixture.get(fuel) / gas.fed.get(fuel);
    // A flame that is out leaves a trace of slow burning.
    if burnt < 0.1 * start[0] / gas.fed.get(fuel) {
        return Ok(None);
    }
    let (runs, volume) = gas.runs(&end);
    let heat = |r: &Reaction| -> f64 {
        let made = r.makes.iter().map(|(g, n)| n * g.enthalpy(298.15));
        -made.sum::<f64>()
    };
    let heats: f64 = gas
        .reactions
        .iter()
        .zip(&runs)
        .map(|(r, x)| heat(r) * x)
        .sum();
    Ok(Some(Stirred {
        stay,
        temperature: gas.temperature(&mixture),
        mixture,
        burnt,
        power: heats / volume,
    }))
}

/// The shortest stay in the vessel, s, at which the flame does not go out, and the
/// vessel just before.
pub fn blow_out(feed: &Feed, pressure: f64, steps: Steps) -> Result<Stirred, BurnError> {
    let gas = Burning::new(feed, pressure, steps)?;
    let (mut out, mut burns) = (1e-9, 10.0);
    let mut last = settled_in(&gas, feed, burns)?.ok_or(BurnError::DoesNotBurn)?;
    if let Some(quick) = settled_in(&gas, feed, out)? {
        return Ok(quick);
    }
    while burns / out > 1.001 {
        let middle = f64::sqrt(out * burns);
        match settled_in(&gas, feed, middle)? {
            Some(s) => (burns, last) = (middle, s),
            None => out = middle,
        }
    }
    Ok(last)
}
