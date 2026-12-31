// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where an order meets a frequency of the waves it drives, and what the
//! wheel does there.
//!
//! Between two speeds a frequency follows `f² = f0² + b W²`. The answer is
//! worked out with the shapes and forces at the nearer of the two, at the
//! frequency the wheel has there; the stress that stands is that of the speed
//! of the resonance.

use super::super::shaken::words;
use super::super::Structure;
use super::model::{runs, AtSpeed};
use super::stream::Blown;
use super::stress::{between, of_motion};
use super::unequal::{self, UnequalAnswer};
use super::ResponsePlan;
use crate::{AnalysisError, Meshed, Watch};
use glam::DVec3;
use kangal_response::round::{driven, largest, swing, Driven, RoundModel};
use kangal_response::{Complex, ResponseError};
use kangal_rotor::DiameterLine;
use std::f64::consts::TAU;

/// The frequency of a driven motion over the speed.
#[derive(Clone, Debug, PartialEq)]
pub struct CurveOf {
    pub diameters: usize,
    /// 1: the wave runs with the turning, -1: against it, 0: it stands.
    pub runs: i8,
    /// Its number among those with these waves, from 1.
    pub number: usize,
    /// Hz as the wheel feels it, at each speed of the plan.
    pub frequencies: Vec<f64>,
}

/// An order at the speed where it shakes a motion most.
#[derive(Clone, Debug)]
pub struct Crossing {
    /// How often a turn the load comes.
    pub order: usize,
    pub diameters: usize,
    pub runs: i8,
    pub number: usize,
    /// rad/s.
    pub speed: f64,
    /// Hz.
    pub frequency: f64,
    /// The damping of this motion here, a part of the critical one.
    pub damping: f64,
    /// The largest way a point swings to one side, mm.
    pub swing: f64,
    /// The motion of the sector, `re cos(w t) - im sin(w t)`, mm.
    pub shape: [Vec<DVec3>; 2],
    /// The stress that swings with it, MPa.
    pub stress: [Vec<[f64; 6]>; 2],
    /// The stress that stands at this speed, MPa.
    pub standing: Vec<[f64; 6]>,
    /// With sectors that are not equal.
    pub unequal: Option<UnequalAnswer>,
}

/// The curves of all driven motions, those of one wave after the other.
pub(super) fn curves(plan: &ResponsePlan, all: &[AtSpeed]) -> Result<Vec<CurveOf>, AnalysisError> {
    let count = plan.wheel.sectors;
    let mut out: Vec<CurveOf> = Vec::new();
    for order in plan.orders() {
        let d = driven(order, count);
        let way = runs(d, count);
        if out
            .iter()
            .any(|c| (c.diameters, c.runs) == (d.diameters, way))
        {
            continue;
        }
        let mut rows = Vec::with_capacity(all.len());
        for a in all {
            rows.push(a.model.frequencies(order).map_err(words)?);
        }
        let motions = rows.iter().map(Vec::len).min().unwrap_or(0);
        out.extend((0..motions).map(|m| CurveOf {
            diameters: d.diameters,
            runs: way,
            number: m + 1,
            frequencies: rows.iter().map(|r| r[m] / TAU).collect(),
        }));
    }
    Ok(out)
}

/// A resonance, not yet in full.
pub(super) struct Met {
    pub order: usize,
    pub driven: Driven,
    runs: i8,
    number: usize,
    /// The first of the two speeds it is between.
    lower: usize,
    /// The nearer of them.
    pub near: usize,
    /// rad/s.
    speed: f64,
    /// Where the answer at the nearer speed is largest, rad/s.
    pub omega: f64,
    /// The node that swings most, and by how much.
    pub node: usize,
    pub swing: f64,
    /// Its own damping.
    pub damping: f64,
    /// The equations and the forces with the stream of its speed.
    model: RoundModel,
    pub force: Vec<Complex>,
}

/// The resonances between the speeds, and those left out because something
/// feeds a wave there: a swing that grows by itself has no peak.
pub(super) struct AllMet {
    pub met: Vec<Met>,
    pub fed: usize,
    /// Some strips swing too fast for their stream.
    pub left_out: bool,
}

/// The damped width of a peak is this part of the frequency times the
/// damping; so many of them to each side are looked at.
const SIDES: f64 = 4.0;

/// All resonances between the speeds.
pub(super) fn find(
    plan: &ResponsePlan,
    all: &[AtSpeed],
    curves: &[CurveOf],
    blown: &Blown,
    watch: &Watch,
) -> Result<AllMet, AnalysisError> {
    let count = plan.wheel.sectors;
    let mut out = AllMet {
        met: Vec::new(),
        fed: 0,
        left_out: false,
    };
    for order in plan.orders() {
        let d = driven(order, count);
        let way = runs(d, count);
        let own = curves
            .iter()
            .filter(|c| (c.diameters, c.runs) == (d.diameters, way));
        for curve in own {
            for lower in 0..all.len() - 1 {
                if (watch.stopped)() {
                    return Err(AnalysisError::Stopped);
                }
                let Some(speed) = meets(order, curve, lower, all) else {
                    continue;
                };
                let [slow, fast] = [all[lower].speed, all[lower + 1].speed];
                let near = lower + usize::from(speed - slow > fast - speed);
                if all[near].own.iter().any(|w| w.damping <= 0.0) {
                    out.fed += 1;
                    continue;
                }
                let (model, one) = all[near].model_at(blown, speed, Some(d), watch)?;
                let mut force = all[near].force(order).to_vec();
                let two = blown.wakes_on(order, &all[near].waves, d, count, speed, &mut force)?;
                out.left_out |= one || two;
                let mut met = Met {
                    damping: plan.damping,
                    model,
                    force,
                    order,
                    driven: d,
                    runs: way,
                    number: curve.number,
                    lower,
                    near,
                    speed,
                    omega: TAU * curve.frequencies[near],
                    node: 0,
                    swing: 0.0,
                };
                match met.settle(plan, &all[near], !blown.is_none())? {
                    true => out.met.push(met),
                    false => out.fed += 1,
                }
            }
        }
    }
    Ok(out)
}

/// The speed between number `lower` and the next at which `order` meets the
/// curve, rad/s.
fn meets(order: usize, curve: &CurveOf, lower: usize, all: &[AtSpeed]) -> Option<f64> {
    let at = |i: usize| (all[i].speed, curve.frequencies[i]);
    let above = |(s, f): (f64, f64)| f - order as f64 * s / TAU;
    let [a, b] = [at(lower), at(lower + 1)];
    // The upper end belongs to the next pair, except for the last.
    let last = lower + 2 == all.len();
    let passes = |p: f64, q: f64| p > 0.0 && (q < 0.0 || (last && q == 0.0)) || p == 0.0;
    if !passes(above(a), above(b)) && !passes(-above(a), -above(b)) {
        return None;
    }
    let line = DiameterLine::through(curve.diameters, curve.number, [a, b]);
    let straight = || {
        let [p, q] = [above(a), above(b)];
        let part = if p == q { 0.0 } else { p / (p - q) };
        a.0 + part * (b.0 - a.0)
    };
    Some(
        line.met_by(order)
            .map_or_else(straight, |s| s.clamp(a.0, b.0)),
    )
}

impl Met {
    /// The weights of the parts of each shape when shaken at `omega`.
    fn weights(&self, at: &AtSpeed, omega: f64) -> Result<Vec<[Complex; 2]>, ResponseError> {
        let block = self.model.block(self.driven);
        let q = self.model.answer(self.order, &self.force, omega)?;
        let mut out = vec![[Complex::ZERO; 2]; at.waves.len()];
        let way = if self.driven.back { -1.0 } else { 1.0 };
        for (i, q) in block.into_iter().zip(q) {
            out[i] = [q, Complex::I * q * way];
        }
        Ok(out)
    }

    /// Finds the node that swings most and the frequency of its peak; false
    /// when a motion of these waves grows by itself. `blown`: more than the
    /// even damping acts.
    fn settle(
        &mut self,
        plan: &ResponsePlan,
        at: &AtSpeed,
        blown: bool,
    ) -> Result<bool, AnalysisError> {
        let [mut least, mut most] = [plan.damping; 2];
        if blown {
            let own = self.model.own(self.driven).map_err(words)?;
            let mine = own
                .get(self.number - 1)
                .ok_or(AnalysisError::BadInput("the waves of the wheel"))?;
            (self.omega, self.damping) = (mine.omega, mine.damping);
            for o in &own {
                (least, most) = (least.min(o.damping), most.max(o.damping));
            }
            if least <= 0.0 {
                return Ok(false);
            }
        }
        let start = self.weights(at, self.omega).map_err(words)?;
        let [re, im] = at.moved(&start);
        let size = |n: usize| {
            let part = |k: usize| Complex::new(re[n][k], im[n][k]);
            swing(&[part(0), part(1), part(2)])
        };
        let node = (0..re.len()).max_by(|a, b| size(*a).total_cmp(&size(*b)));
        self.node = node.ok_or(AnalysisError::BadInput("the mesh"))?;
        let away = (SIDES * most).min(0.5);
        let range = [self.omega * (1.0 - away), self.omega * (1.0 + away)];
        let of = |omega: f64| -> Result<f64, ResponseError> {
            let weights = self.weights(at, omega)?;
            Ok(swing(&at.moved_at(self.node, &weights)))
        };
        let step = 0.25 * least * self.omega;
        (self.omega, self.swing) = largest(range, step, of).map_err(words)?;
        Ok(true)
    }

    /// Shape and stresses, and what sectors that are not equal make of them.
    pub(super) fn in_full(
        &self,
        structure: &Structure,
        meshed: &Meshed,
        plan: &ResponsePlan,
        all: &[AtSpeed],
        blown: &Blown,
        watch: &mut Watch,
    ) -> Result<Crossing, AnalysisError> {
        let at = &all[self.near];
        let shape = at.moved(&self.weights(at, self.omega).map_err(words)?);
        let pair = [&all[self.lower], &all[self.lower + 1]];
        Ok(Crossing {
            order: self.order,
            diameters: self.driven.diameters,
            runs: self.runs,
            number: self.number,
            speed: self.speed,
            frequency: self.order as f64 * self.speed / TAU,
            damping: self.damping,
            swing: self.swing,
            stress: of_motion(structure, meshed, &shape, watch)?,
            standing: between(pair.map(|a| &a.standing), pair.map(|a| a.speed), self.speed),
            unequal: match plan.deviations.is_some() {
                true => {
                    let model = at.model_at(blown, self.speed, None, watch)?.0;
                    let body = (structure, meshed);
                    Some(unequal::answer(self, body, plan, at, &model, watch)?)
                }
                false => None,
            },
            shape,
        })
    }
}
