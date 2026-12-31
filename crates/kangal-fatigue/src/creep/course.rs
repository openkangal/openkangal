// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep while loads and temperatures change (docs/design/creep-life.md):
//! a course in hours that comes again and again. Between two of its points
//! stress and temperature change evenly; each short piece uses the share
//! `dt / t_r` of the life (Robinson) and strains further from where the last
//! one ended (strain hardening).

use super::mission::Temperature;
use super::{LarsonMiller, Norton, RuptureStress};
use crate::error::{positive, FatigueError};
use crate::safety::largest_factor;

/// How often each case acts at a moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    /// From the start of the course, not falling; two at the same hour are a
    /// jump.
    pub hours: f64,
    /// One for each field.
    pub factors: Vec<f64>,
}

/// The temperature at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warmth<'a> {
    pub hours: f64,
    pub temperature: Temperature<'a>,
}

/// Creep laws at rising temperatures, K. Between two of them the logarithm
/// of the rate is straight; outside, the nearest one goes on.
#[derive(Clone, Debug, PartialEq)]
pub struct CreepLaws(pub Vec<(f64, Norton)>);

/// One run through loads and temperatures.
#[derive(Clone, Debug)]
pub struct Course<'a> {
    /// The stress tensors of each case, one for each node.
    pub fields: Vec<&'a [[f64; 6]]>,
    /// Stresses that are always there.
    pub constant: Option<&'a [[f64; 6]]>,
    /// The loads; the last ones stay to the end.
    pub moments: Vec<Moment>,
    /// The temperatures; before the first and after the last they stay.
    pub warmth: Vec<Warmth<'a>>,
    pub hours: f64,
    pub rupture: LarsonMiller,
    pub rupture_stress: RuptureStress,
    /// `None`: strain is not asked for.
    pub creep: Option<CreepLaws>,
}

/// What one run does to a node.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Used {
    /// The share of the time to rupture.
    pub damage: f64,
    /// `strain^(1 / p)` of one run, p the time exponent: it adds up over
    /// runs, the strain does not. Use [`Course::strain`].
    pub growth: f64,
    /// Creep that matters lay outside the tests.
    pub outside: bool,
}

/// A piece of the course at one node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// From and to, h.
    pub hours: [f64; 2],
    /// MPa and K at both ends.
    pub stress: [f64; 2],
    pub temperature: [f64; 2],
    pub damage: f64,
}

/// A piece between two points of loads or temperatures.
struct Span {
    hours: [f64; 2],
    factors: [Vec<f64>; 2],
    /// Between which warmths, and how far from the first to the second.
    warm: [usize; 2],
    parts: [f64; 2],
}

/// Within one step the stress may change by this part of the larger one, and
/// the temperature by so many K.
const STRESS_STEP: f64 = 0.05;
const HEAT_STEP: f64 = 4.0;
const MOST_STEPS: f64 = 200.0;
/// A share of the life per run below which it does not matter where the tests
/// end.
const SMALL: f64 = 1e-9;
/// The highest reserve looked for, K.
const RESERVE: f64 = 2000.0;

impl CreepLaws {
    /// Its exponent of the time, that of the hottest law: metals lose the
    /// first, slowing part of creep as they get hotter.
    fn exponent(&self) -> f64 {
        self.0.last().map_or(1.0, |l| l.1.time_exponent)
    }

    /// The strain of the first hour.
    pub(super) fn first_hour(&self, stress: f64, kelvin: f64) -> f64 {
        let own = |i: usize| self.0[i].1.strain(stress, kelvin, 1.0);
        let next = self.0.partition_point(|l| l.0 <= kelvin);
        if next == 0 || next == self.0.len() {
            return own(next.saturating_sub(1));
        }
        let (a, b) = (self.0[next - 1].0, self.0[next].0);
        let part = (kelvin - a) / (b - a);
        let (low, high) = (own(next - 1), own(next));
        if low <= 0.0 || high <= 0.0 {
            return 0.0;
        }
        (low.ln() * (1.0 - part) + high.ln() * part).exp()
    }

    /// The creep strain after `hours` more at a constant stress and
    /// temperature, from `strain` on.
    pub fn after(&self, strain: f64, stress: f64, kelvin: f64, hours: f64) -> f64 {
        let first = self.first_hour(stress.max(0.0), kelvin);
        if stress <= 0.0 || hours <= 0.0 || first <= 0.0 {
            return strain;
        }
        let p = self.exponent();
        first * ((strain / first).powf(1.0 / p) + hours).powf(p)
    }

    fn check(&self) -> Result<(), FatigueError> {
        let rising = self.0.windows(2).all(|w| w[0].0 < w[1].0);
        if self.0.is_empty() || !rising {
            return Err(FatigueError::BadInput("creep laws at rising temperatures"));
        }
        self.0.iter().try_for_each(|l| l.1.check())
    }
}

impl Course<'_> {
    pub fn nodes(&self) -> usize {
        self.fields.first().map_or(0, |f| f.len())
    }

    pub fn check(&self) -> Result<(), FatigueError> {
        let nodes = self.nodes();
        if nodes == 0 {
            return Err(FatigueError::BadInput("a case on a mesh with nodes"));
        }
        let same = |got: usize| match got == nodes {
            true => Ok(()),
            false => Err(FatigueError::Sizes {
                expected: nodes,
                got,
            }),
        };
        for f in self.fields.iter().chain(&self.constant) {
            same(f.len())?;
            if f.iter().flatten().any(|s| !s.is_finite()) {
                return Err(FatigueError::BadInput("a stress that is no number"));
            }
        }
        positive(self.hours, "the hours of a run")?;
        let loads: Vec<f64> = self.moments.iter().map(|m| m.hours).collect();
        let heat: Vec<f64> = self.warmth.iter().map(|w| w.hours).collect();
        if !in_order(&loads) || !in_order(&heat) {
            return Err(FatigueError::BadInput(
                "loads and temperatures over hours that do not fall",
            ));
        }
        for m in &self.moments {
            if m.factors.len() != self.fields.len() {
                return Err(FatigueError::Factors {
                    cases: self.fields.len(),
                    given: m.factors.len(),
                });
            }
            if m.factors.iter().any(|f| !f.is_finite()) {
                return Err(FatigueError::BadInput("the size of the loads at a moment"));
            }
        }
        for w in &self.warmth {
            match w.temperature {
                Temperature::Even(t) => positive(t, "a temperature, in kelvin").map(drop)?,
                Temperature::Field(f) => {
                    same(f.len())?;
                    for t in f {
                        positive(*t, "a temperature, in kelvin")?;
                    }
                }
            }
        }
        if !(0.0..=1.0).contains(&self.rupture_stress.0) {
            return Err(FatigueError::BadInput(
                "a part of the principal stress from 0 to 1",
            ));
        }
        self.rupture.check()?;
        self.creep.as_ref().map_or(Ok(()), CreepLaws::check)
    }

    /// What one run does at each node. `progress` as in
    /// [`compute`](crate::compute).
    pub fn run(&self, progress: &mut dyn FnMut(f64) -> bool) -> Result<Vec<Used>, FatigueError> {
        self.check()?;
        if !progress(0.0) {
            return Err(FatigueError::Stopped);
        }
        let spans = self.spans();
        let used = kangal_geom::parallel::map(self.nodes(), |node| self.at(&spans, node, 0.0));
        progress(1.0);
        Ok(used)
    }

    /// The creep strain after `runs` runs that each do `one`.
    pub fn strain(&self, one: Used, runs: f64) -> f64 {
        let p = self.creep.as_ref().map_or(1.0, CreepLaws::exponent);
        (one.growth * runs).powf(p)
    }

    /// The runs until the creep strain reaches `strain`.
    pub fn runs_to(&self, one: Used, strain: f64) -> f64 {
        let p = self.creep.as_ref().map_or(1.0, CreepLaws::exponent);
        strain.powf(1.0 / p) / one.growth
    }

    /// How much hotter, in K, the whole course could be at `node` until
    /// `used` of the damage of one run reaches 1; 0 when it is there already,
    /// infinite when nothing reaches it.
    pub fn reserve(&self, node: usize, used: impl Fn(f64) -> f64) -> f64 {
        let spans = self.spans();
        let at = |hotter: f64| used(self.at(&spans, node, hotter.min(RESERVE)).damage);
        if at(0.0) > 1.0 {
            return 0.0;
        }
        let found = largest_factor(1.0, at);
        match found >= RESERVE {
            true => f64::INFINITY,
            false => found,
        }
    }

    /// The course at one node, piece by piece.
    pub fn pieces(&self, node: usize) -> Vec<Piece> {
        let of = |s: &Span| {
            let mut one = Used::default();
            self.add(s, node, 0.0, &mut one);
            let [first, last] = [0.0, 1.0].map(|part| self.state(s, node, part));
            Piece {
                hours: s.hours,
                stress: [first.0, last.0],
                temperature: [first.1, last.1],
                damage: one.damage,
            }
        };
        self.spans().iter().map(of).collect()
    }

    /// The pieces between all points, those without time left out.
    fn spans(&self) -> Vec<Span> {
        let loads = self.moments.iter().map(|m| m.hours);
        let mut hours: Vec<f64> = loads.chain(self.warmth.iter().map(|w| w.hours)).collect();
        hours.extend([0.0, self.hours]);
        hours.retain(|h| *h <= self.hours);
        hours.sort_by(f64::total_cmp);
        hours.dedup();
        let of = |w: &[f64]| {
            let hours = [w[0], w[1]];
            let middle = 0.5 * (w[0] + w[1]);
            let (warm, parts) = around(self.warmth.iter().map(|x| x.hours), middle, hours);
            let ([a, b], own) = around(self.moments.iter().map(|x| x.hours), middle, hours);
            let mixed = |part: f64| {
                let both = self.moments[a].factors.iter().zip(&self.moments[b].factors);
                both.map(|(a, b)| a + part * (b - a)).collect()
            };
            Span {
                hours,
                factors: own.map(mixed),
                warm,
                parts,
            }
        };
        hours.windows(2).map(of).collect()
    }

    fn tensor(&self, factors: &[f64], node: usize) -> [f64; 6] {
        let mut out = self.constant.map_or([0.0; 6], |c| c[node]);
        for (field, factor) in self.fields.iter().zip(factors) {
            for (o, v) in out.iter_mut().zip(&field[node]) {
                *o += factor * v;
            }
        }
        out
    }

    /// Stress and temperature at `part` of the way through a piece.
    fn state(&self, s: &Span, node: usize, part: f64) -> (f64, f64) {
        let ends = s.factors.each_ref().map(|f| self.tensor(f, node));
        self.between(s, node, &ends, part)
    }

    fn between(&self, s: &Span, node: usize, ends: &[[f64; 6]; 2], part: f64) -> (f64, f64) {
        let tensor: [f64; 6] =
            std::array::from_fn(|i| ends[0][i] + part * (ends[1][i] - ends[0][i]));
        let [a, b] = s.warm.map(|i| self.warmth[i].temperature.at(node));
        let on = s.parts[0] + part * (s.parts[1] - s.parts[0]);
        (self.rupture_stress.of(&tensor), a + on * (b - a))
    }

    fn at(&self, spans: &[Span], node: usize, hotter: f64) -> Used {
        let mut out = Used::default();
        for s in spans {
            self.add(s, node, hotter, &mut out);
        }
        out
    }

    /// Adds what one piece does, in steps taken at their middle.
    fn add(&self, s: &Span, node: usize, hotter: f64, out: &mut Used) {
        let ends = s.factors.each_ref().map(|f| self.tensor(f, node));
        let [first, last] = [0.0, 1.0].map(|part| self.between(s, node, &ends, part));
        // A stress that turns round is large at both ends and small between.
        let change = std::array::from_fn(|i| ends[1][i] - ends[0][i]);
        let changed = kangal_post::von_mises(&change) / first.0.max(last.0).max(f64::MIN_POSITIVE);
        let warmer = (last.1 - first.1).abs();
        let steps = (changed / STRESS_STEP).max(warmer / HEAT_STEP);
        let steps = steps.ceil().clamp(1.0, MOST_STEPS);
        let hours = (s.hours[1] - s.hours[0]) / steps;
        for i in 0..steps as usize {
            let (stress, kelvin) = self.between(s, node, &ends, (i as f64 + 0.5) / steps);
            let kelvin = kelvin + hotter;
            let share = hours / self.rupture.hours(stress, kelvin);
            out.damage += share;
            out.outside |= share > SMALL && !self.rupture.covers(stress, kelvin);
            if let Some(laws) = &self.creep {
                if stress > 0.0 {
                    let own = laws.first_hour(stress, kelvin);
                    out.growth += own.powf(1.0 / laws.exponent()) * hours;
                }
            }
        }
    }
}

/// Is there one, and does none fall?
fn in_order(hours: &[f64]) -> bool {
    hours.iter().all(|h| h.is_finite() && *h >= 0.0)
        && hours.windows(2).all(|w| w[0] <= w[1])
        && !hours.is_empty()
}

/// The two points around the hour `middle`, and how far from the first to the
/// second the `ends` lie.
fn around(
    points: impl Iterator<Item = f64> + Clone,
    middle: f64,
    ends: [f64; 2],
) -> ([usize; 2], [f64; 2]) {
    let after = points.clone().take_while(|h| *h <= middle).count();
    let all = points.clone().count();
    if after == 0 || after == all {
        let only = after.saturating_sub(1);
        return ([only; 2], [0.0; 2]);
    }
    let mut own = points.skip(after - 1);
    let (a, b) = (own.next().unwrap_or(0.0), own.next().unwrap_or(1.0));
    ([after - 1, after], ends.map(|h| (h - a) / (b - a)))
}
