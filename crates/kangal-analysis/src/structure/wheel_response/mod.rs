// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much a wheel of equal sectors swings, and how high its stress gets,
//! when it turns past loads that stand around it; and how much more when its
//! sectors are not quite equal (docs/design/wheel-response.md). The reduced
//! equations are those of [`kangal_response::round`].
//!
//! * `force.rs`: the loads on the waves.
//! * `model.rs`: the wheel at each speed.
//! * `crossing.rs`: where an order meets a frequency, and the answer there.
//! * `unequal.rs`: the same with sectors that deviate.
//! * `stream.rs`, `blade.rs`: what a stream past the blades does.
//! * `stress.rs`: stresses that swing on top of those that stand.

mod blade;
mod crossing;
mod force;
mod model;
mod stream;
mod stress;
mod unequal;

pub use crossing::{Crossing, CurveOf};
pub use force::{Acts, RoundLoad};
pub use model::OwnWave;
pub use stream::{BladeStream, StreamTold, Wakes, WaveDamping};
pub use stress::{amplitudes, signed_means};
pub use unequal::{Deviations, UnequalAnswer};

use super::wheel::WheelPlan;
use super::Structure;
use crate::{AnalysisError, Meshed, Watch, MAX_MODES};
use model::AtSpeed;
use stream::Blown;

/// The wheel, its speeds and what stands around it.
#[derive(Clone, Debug)]
pub struct ResponsePlan {
    /// The sector with its loads that stand still on it. Its speed is not
    /// used.
    pub wheel: WheelPlan,
    /// rad/s, rising, two at least.
    pub speeds: Vec<f64>,
    /// How many motions of every number of waves.
    pub modes: usize,
    pub around: Vec<RoundLoad>,
    /// Of every motion, a part of the critical one, without the stream.
    pub damping: f64,
    /// Waves with a damping of their own in its place.
    pub by_wave: Vec<WaveDamping>,
    /// Its damping comes on top, and its wakes push.
    pub stream: Option<BladeStream>,
    pub deviations: Deviations,
    /// So many resonances, those that swing most, are worked out in full.
    pub at_most: usize,
}

/// What a wheel does between its speeds.
#[derive(Clone, Debug)]
pub struct WheelAnswer {
    /// The resonances worked out in full, the highest stress first.
    pub crossings: Vec<Crossing>,
    /// How many more there are.
    pub left_out: usize,
    /// Of every driven motion the frequency at each speed.
    pub curves: Vec<CurveOf>,
    /// The stress that stands at the highest speed.
    pub standing: Vec<[f64; 6]>,
    /// Displacement with it, mm.
    pub displacement: Vec<glam::DVec3>,
    /// The largest part of the equations that is left.
    pub remainder: f64,
    /// Of each speed all waves both ways round, when not all have the same
    /// damping.
    pub own: Vec<Vec<OwnWave>>,
    /// So many resonances lie where something feeds a wave: no peak is given.
    pub fed: usize,
    /// How the stream meets the blades at the highest speed, for the slowest
    /// wave there.
    pub stream: Option<StreamTold>,
    /// Some strips swing too fast for the stream and were left out.
    pub too_quick: bool,
}

impl ResponsePlan {
    /// The orders that drive the wheel, rising.
    fn orders(&self) -> Vec<usize> {
        let own = |l: &RoundLoad| {
            let count = l.count;
            (1..=l.amplitudes.len()).map(move |m| count * m)
        };
        let mut all: Vec<usize> = self.around.iter().flat_map(own).collect();
        if let Some(w) = self.stream.as_ref().and_then(|s| s.wakes) {
            all.extend((1..=w.harmonics).map(|m| w.count * m));
        }
        all.sort_unstable();
        all.dedup();
        all
    }

    fn check(&self) -> Result<(), AnalysisError> {
        let bad = |what| Err(AnalysisError::BadInput(what));
        let rising = self.speeds.windows(2).all(|w| w[0] < w[1]);
        let first = self.speeds.first().is_some_and(|s| *s >= 0.0);
        if self.speeds.len() < 2 || !rising || !first {
            return bad("two or more rising speeds");
        }
        if !(1..=MAX_MODES).contains(&self.modes) {
            return bad("the number of motions");
        }
        if !(self.damping > 0.0 && self.damping < 1.0) {
            return bad("the damping");
        }
        if self.orders().is_empty() || self.around.iter().any(|l| !l.is_usable()) {
            return bad("the loads that stand around the wheel");
        }
        if let Some(stream) = &self.stream {
            stream.check(self.speeds[self.speeds.len() - 1])?;
        }
        let sound = |w: &WaveDamping| w.damping.is_finite() && w.damping.abs() < 1.0;
        if !self.by_wave.iter().all(sound) {
            return bad("the damping of the waves");
        }
        self.deviations.check(self.wheel.sectors)
    }

    /// How many times [`crate::Stage::Solve`] comes.
    pub fn stages(&self) -> usize {
        self.speeds.len() + 1
    }
}

/// Computes `plan` on the mesh of a sector.
pub fn compute_wheel_response_on(
    structure: &Structure,
    meshed: &Meshed,
    plan: &ResponsePlan,
    watch: &mut Watch,
) -> Result<WheelAnswer, AnalysisError> {
    plan.check()?;
    let blown = Blown::new(meshed, &plan.wheel, plan.stream.as_ref(), &plan.by_wave)?;
    blown.check(plan.speeds[plan.speeds.len() - 1])?;
    let mut all = Vec::with_capacity(plan.speeds.len());
    for &speed in &plan.speeds {
        all.push(AtSpeed::new(structure, meshed, plan, &blown, speed, watch)?);
    }
    let curves = crossing::curves(plan, &all)?;
    crate::compute::start(watch, crate::Stage::Solve)?;
    let crossing::AllMet {
        met: mut found,
        fed,
        left_out: too_quick,
    } = crossing::find(plan, &all, &curves, &blown, watch)?;
    // The stress follows the speed of the motion.
    let fast = |c: &crossing::Met| c.swing * c.omega;
    found.sort_by(|a, b| fast(b).total_cmp(&fast(a)));
    let left_out = found.len().saturating_sub(plan.at_most);
    found.truncate(plan.at_most);
    let mut crossings = Vec::with_capacity(found.len());
    for met in &found {
        crossings.push(met.in_full(structure, meshed, plan, &all, &blown, watch)?);
    }
    let high = |c: &Crossing| {
        amplitudes(&c.stress)
            .into_iter()
            .fold(0.0, kangal_field::larger)
    };
    crossings.sort_by(|a, b| high(b).total_cmp(&high(a)));
    let remainder = all
        .iter()
        .map(|a| a.remainder)
        .fold(0.0, kangal_field::larger);
    let own = match blown.is_none() {
        true => Vec::new(),
        false => all.iter().map(|a| a.own.clone()).collect(),
    };
    let last = all.pop().ok_or(AnalysisError::BadInput("the speeds"))?;
    let slowest = last.model.waves.iter().map(|w| w.omega2.sqrt());
    Ok(WheelAnswer {
        stream: slowest
            .reduce(f64::min)
            .and_then(|w| blown.told(last.speed, w)),
        too_quick: too_quick || last.left_out,
        own,
        fed,
        crossings,
        left_out,
        curves,
        standing: last.standing,
        displacement: last.displacement,
        remainder,
    })
}
