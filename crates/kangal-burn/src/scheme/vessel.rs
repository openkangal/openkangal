// SPDX-License-Identifier: AGPL-3.0-or-later
//! A kilogram of gas whose steps go on: shut in at constant pressure or volume, which is
//! also gas that runs through a tube without mixing along it, or in a stirred vessel that is
//! fed and left all the time.

use super::Scheme;
use crate::gas::R;
use crate::stiff::{After, Course};
use crate::{BurnError, Ignition};

/// mol in a kilogram: less is not looked at, some 3e-12 of it.
const SMALL: f64 = 1e-10;
const ERROR: f64 = 1e-4;
/// Temperatures are followed in so many K, to be of the size of the amounts.
const WARM: f64 = 1000.0;
/// So far below the band of its heats gas is still taken, K: 25 °C with heats from 300 K.
const BELOW: f64 = 10.0;

/// A kilogram of gas.
#[derive(Clone, Debug, PartialEq)]
pub struct Lot {
    /// mol of each gas of the scheme.
    pub mol: Vec<f64>,
    /// K
    pub temperature: f64,
}

/// What stays the same while the gas burns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Keeps {
    /// Pa
    Pressure(f64),
    /// The pressure at the start, Pa; the volume then stays.
    Volume(f64),
}

/// What enters a stirred vessel all the time.
#[derive(Clone, Debug, PartialEq)]
pub struct Inflow {
    /// mol of each gas in a kilogram.
    pub mol: Vec<f64>,
    /// J/kg, with the heats of formation; what the vessel gives off is taken off.
    pub enthalpy: f64,
    /// The mean stay, s.
    pub stay: f64,
}

/// The gas at one time.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub time: f64,
    pub lot: Lot,
    /// m³/kg
    pub volume: f64,
}

/// A gas on its way.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub course: Vec<Moment>,
}

impl Lot {
    /// Of all gases together, mol.
    pub fn amount(&self) -> f64 {
        self.mol.iter().sum()
    }

    pub fn enthalpy(&self, scheme: &Scheme) -> f64 {
        enthalpy(scheme, &self.mol, self.temperature)
    }

    /// The share of the gas in place `i` by amount.
    pub fn share(&self, i: usize) -> f64 {
        self.mol[i].max(0.0) / self.amount()
    }
}

/// J/kg
pub(super) fn enthalpy(scheme: &Scheme, mol: &[f64], t: f64) -> f64 {
    let each = scheme.gases.iter().zip(mol);
    each.map(|(g, n)| n * g.enthalpy(t)).sum()
}

struct Vessel<'a> {
    scheme: &'a Scheme,
    keeps: Kept,
    enters: Option<&'a Inflow>,
}

#[derive(Clone, Copy)]
enum Kept {
    /// Pa
    Pressure(f64),
    /// m³/kg
    Volume(f64),
}

impl Vessel<'_> {
    /// mol/m³ of each gas, and the volume of the kilogram.
    fn held(&self, mol: &[f64], t: f64) -> (Vec<f64>, f64) {
        let volume = match self.keeps {
            Kept::Pressure(p) => mol.iter().map(|n| n.max(0.0)).sum::<f64>() * R * t / p,
            Kept::Volume(v) => v,
        };
        (mol.iter().map(|n| n.max(0.0) / volume).collect(), volume)
    }

    /// The heat that warms the gas by a kelvin, J/(kg K), and the heat a mol of each gas takes
    /// with it when it is made, J/mol.
    fn heats(&self, mol: &[f64], t: f64) -> (f64, Vec<f64>) {
        let gases = &self.scheme.gases;
        let warms = |n: &f64, g: &super::Species| n.max(0.0) * g.heat_capacity(t);
        let capacity: f64 = mol.iter().zip(gases).map(|(n, g)| warms(n, g)).sum();
        match self.keeps {
            Kept::Pressure(_) => (capacity, gases.iter().map(|g| g.enthalpy(t)).collect()),
            Kept::Volume(_) => {
                let amount: f64 = mol.iter().map(|n| n.max(0.0)).sum();
                let own = gases.iter().map(|g| g.enthalpy(t) - R * t);
                (capacity - amount * R, own.collect())
            }
        }
    }

    /// `state`: mol of each gas and the temperature over [`WARM`].
    fn change(&self, state: &[f64]) -> Vec<f64> {
        let (mol, t) = parted(state);
        let (held, volume) = self.held(mol, t);
        let made = self.scheme.made(&self.scheme.goes(t, &held));
        let (capacity, heats) = self.heats(mol, t);
        let mut out: Vec<f64> = made.iter().map(|w| w * volume).collect();
        let mut warms = -out.iter().zip(&heats).map(|(n, h)| n * h).sum::<f64>();
        if let Some(e) = self.enters {
            for (to, (comes, own)) in out.iter_mut().zip(e.mol.iter().zip(mol)) {
                *to += (comes - own) / e.stay;
            }
            warms += (e.enthalpy - enthalpy(self.scheme, &e.mol, t)) / e.stay;
        }
        out.push(warms / capacity / WARM);
        out
    }

    /// How [`Self::change`] follows each number of the state, by that number.
    fn slopes(&self, state: &[f64], first: &[f64]) -> Vec<Vec<f64>> {
        let (mol, t) = parted(state);
        let (held, volume) = self.held(mol, t);
        let (made, mut out) = self.scheme.slopes(t, &held);
        if let Kept::Pressure(_) = self.keeps {
            // A mol more of any gas makes room for all, and thins the others.
            let mut rest = made;
            for (by, c) in out.iter().zip(&held) {
                rest.iter_mut().zip(by).for_each(|(r, s)| *r -= c * s);
            }
            let one = volume / mol.iter().map(|n| n.max(0.0)).sum::<f64>();
            for by in &mut out {
                by.iter_mut().zip(&rest).for_each(|(s, r)| *s += one * r);
            }
        }
        let (capacity, heats) = self.heats(mol, t);
        for (j, by) in out.iter_mut().enumerate() {
            let warms: f64 = by.iter().zip(&heats).map(|(s, h)| s * h).sum();
            if let Some(e) = self.enters {
                by[j] -= 1.0 / e.stay;
            }
            by.push(-warms / capacity / WARM);
        }
        let mut warmer = state.to_vec();
        let last = warmer.len() - 1;
        let by = 1e-6 * warmer[last];
        warmer[last] += by;
        let other = self.change(&warmer);
        out.push(other.iter().zip(first).map(|(a, b)| (a - b) / by).collect());
        out
    }

    /// Follows `start` for `time` s; `see` stops it by `false`.
    fn follow(
        &self,
        start: &Lot,
        time: f64,
        see: &mut dyn FnMut(&Moment) -> bool,
    ) -> Result<Lot, BurnError> {
        let [low, high] = self.scheme.band();
        let change = |y: &[f64]| self.change(y);
        let slopes = |y: &[f64], first: &[f64]| self.slopes(y, first);
        let course = Course {
            change: &change,
            slopes: Some(&slopes),
            small: SMALL,
            error: ERROR,
        };
        let mut state = start.mol.clone();
        state.push(start.temperature / WARM);
        let mut left = !within(start.temperature, low, high);
        if left {
            return Err(BurnError::OutOfRange);
        }
        let end = course.follow(&state, time, &mut |at, y| {
            let (mol, t) = parted(y);
            left = !within(t, low, high);
            let moment = Moment {
                time: at,
                lot: Lot {
                    mol: mol.to_vec(),
                    temperature: t,
                },
                volume: self.held(mol, t).1,
            };
            match !left && see(&moment) {
                true => After::Go,
                false => After::Stop,
            }
        })?;
        if left {
            return Err(BurnError::OutOfRange);
        }
        let (mol, temperature) = parted(&end);
        Ok(Lot {
            mol: mol.to_vec(),
            temperature,
        })
    }
}

fn within(t: f64, low: f64, high: f64) -> bool {
    t >= low - BELOW && t <= high
}

fn parted(state: &[f64]) -> (&[f64], f64) {
    let (last, mol) = state.split_last().expect("a state has a temperature");
    // A trial step may lead anywhere.
    (mol, (last * WARM).clamp(100.0, 10_000.0))
}

impl Scheme {
    /// `start` shut in for `time` s without heat from outside. In a tube the time is the way
    /// over the speed. `go` is asked after every step whether to go on.
    pub fn runs(
        &self,
        start: &Lot,
        keeps: Keeps,
        time: f64,
        go: &dyn Fn() -> bool,
    ) -> Result<Run, BurnError> {
        if !(time > 0.0 && time.is_finite()) {
            return Err(BurnError::BadInput("the time"));
        }
        let of_start = |p: f64| start.amount() * R * start.temperature / p;
        let (Keeps::Pressure(p) | Keeps::Volume(p)) = keeps;
        if !(p > 0.0 && p.is_finite()) {
            return Err(BurnError::BadInput("the pressure"));
        }
        let vessel = Vessel {
            scheme: self,
            keeps: match keeps {
                Keeps::Pressure(p) => Kept::Pressure(p),
                Keeps::Volume(p) => Kept::Volume(of_start(p)),
            },
            enters: None,
        };
        let mut course = vec![Moment {
            time: 0.0,
            lot: start.clone(),
            volume: of_start(p),
        }];
        let mut stopped = false;
        vessel.follow(start, time, &mut |m| {
            course.push(m.clone());
            stopped = !go();
            !stopped
        })?;
        match stopped {
            true => Err(BurnError::Stopped),
            false => Ok(Run { course }),
        }
    }

    /// What a stirred vessel comes to that holds `start` first.
    pub fn stirs(
        &self,
        start: &Lot,
        enters: &Inflow,
        pressure: f64,
        go: &dyn Fn() -> bool,
    ) -> Result<Lot, BurnError> {
        if !(enters.stay > 0.0 && enters.stay.is_finite()) {
            return Err(BurnError::BadInput("the time in the vessel"));
        }
        if !(pressure > 0.0 && pressure.is_finite()) {
            return Err(BurnError::BadInput("the pressure"));
        }
        let vessel = Vessel {
            scheme: self,
            keeps: Kept::Pressure(pressure),
            enters: Some(enters),
        };
        let all: f64 = enters.mol.iter().sum();
        let (mut stopped, mut still) = (false, false);
        let end = vessel.follow(start, 1000.0 * enters.stay, &mut |m| {
            stopped = !go();
            let mut state = m.lot.mol.clone();
            state.push(m.lot.temperature / WARM);
            let moves = vessel.change(&state);
            let (warms, gases) = moves.split_last().expect("a state has a temperature");
            let most = gases
                .iter()
                .map(|c| c.abs())
                .fold(0.0, kangal_field::larger);
            // Nothing moves by a ten millionth of all in a stay, nor by a thousandth of a kelvin.
            still = most * enters.stay < 1e-7 * all && (warms * WARM * enters.stay).abs() < 1e-3;
            !stopped && !still
        })?;
        match (stopped, still) {
            (true, _) => Err(BurnError::Stopped),
            (_, false) => Err(BurnError::NotSettled),
            _ => Ok(end),
        }
    }
}

impl Run {
    pub fn end(&self) -> &Moment {
        self.course.last().expect("a run has its start")
    }

    /// When it warms fastest, if it gets some 300 K hotter.
    pub fn ignition(&self) -> Ignition {
        let course: Vec<[f64; 2]> = (self.course.iter())
            .map(|m| [m.time, m.lot.temperature])
            .collect();
        let hottest = course.iter().map(|c| c[1]).fold(0.0, kangal_field::larger);
        let mut fastest = (0.0, 0.0);
        for w in course.windows(2) {
            let rises = (w[1][1] - w[0][1]) / (w[1][0] - w[0][0]);
            if rises > fastest.0 {
                fastest = (rises, 0.5 * (w[0][0] + w[1][0]));
            }
        }
        Ignition {
            after: (hottest > course[0][1] + 300.0).then_some(fastest.1),
            course,
        }
    }
}
