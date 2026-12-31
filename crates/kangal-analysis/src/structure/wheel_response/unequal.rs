// SPDX-License-Identifier: AGPL-3.0-or-later
//! A resonance with sectors that are not equal: how much more the worst one
//! swings, and its shape and stress.

use super::super::shaken::words;
use super::super::Structure;
use super::crossing::Met;
use super::model::AtSpeed;
use super::stress::of_motion;
use super::ResponsePlan;
use crate::{AnalysisError, Meshed, Watch};
use glam::DVec3;
use kangal_response::round::{largest, scattered, swing, RoundModel, Unequal};
use kangal_response::ResponseError;

/// How the sectors differ. Each swings faster alone than the equal one by
/// `given[j]`, a part of its frequency; a wheel from the works has more or
/// less of it, spread by the bell curve.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deviations {
    /// One for each sector; empty: none is known.
    pub given: Vec<f64>,
    /// The standard deviation of the spread, on top of those given.
    pub spread: f64,
    /// So many wheels with that spread are computed.
    pub wheels: usize,
}

impl Deviations {
    /// Is there any?
    pub fn is_some(&self) -> bool {
        self.given.iter().any(|e| *e != 0.0) || self.spread > 0.0
    }

    pub(super) fn check(&self, sectors: usize) -> Result<(), AnalysisError> {
        let sound = |e: &f64| e.is_finite() && e.abs() < 0.5;
        let fits = self.given.is_empty() || self.given.len() == sectors;
        let spread = (0.0..0.15).contains(&self.spread) && (self.spread == 0.0 || self.wheels > 0);
        if fits && spread && self.given.iter().all(sound) {
            return Ok(());
        }
        Err(AnalysisError::BadInput("the deviations of the sectors"))
    }

    /// The wheels to compute.
    fn wheels(&self, sectors: usize) -> Vec<Vec<f64>> {
        let given = |j: usize| self.given.get(j).copied().unwrap_or(0.0);
        if self.spread == 0.0 {
            return vec![(0..sectors).map(given).collect()];
        }
        let one = |seed: usize| {
            let more = scattered(sectors, self.spread, seed as u64);
            more.iter().enumerate().map(|(j, e)| e + given(j)).collect()
        };
        (1..=self.wheels).map(one).collect()
    }
}

/// What unequal sectors do at a resonance.
#[derive(Clone, Debug)]
pub struct UnequalAnswer {
    /// Of every wheel computed: how many times the swing of the equal wheel
    /// its worst sector has; rising.
    pub factors: Vec<f64>,
    /// The deviations of the worst wheel.
    pub deviations: Vec<f64>,
    /// Its worst sector, from 0.
    pub sector: usize,
    /// Where it swings most, Hz.
    pub frequency: f64,
    /// Motion (mm) and stress (MPa) of that sector, as in
    /// [`super::Crossing`].
    pub shape: [Vec<DVec3>; 2],
    pub stress: [Vec<[f64; 6]>; 2],
}

/// The deviations pull the frequencies apart by so many times their size.
const APART: f64 = 4.0;

struct Worst {
    factor: f64,
    omega: f64,
    off: Vec<f64>,
}

pub(super) fn answer(
    met: &Met,
    (structure, meshed): (&Structure, &Meshed),
    plan: &ResponsePlan,
    at: &AtSpeed,
    model: &RoundModel,
    watch: &mut Watch,
) -> Result<UnequalAnswer, AnalysisError> {
    let sectors = plan.wheel.sectors;
    let stopped = watch.stopped;
    let mut factors = Vec::new();
    let mut worst: Option<Worst> = None;
    let solved = |off: &[f64]| Unequal::new(model, met.order, &met.force, off).map_err(words);
    // The stream damps some waves more than others.
    let own = at.own.iter().map(|w| w.damping);
    let [mut least, mut calm] = [plan.damping; 2];
    for d in own {
        (least, calm) = (least.min(d), calm.max(d));
    }
    for off in plan.deviations.wheels(sectors) {
        let wheel = solved(&off)?;
        let most = off.iter().fold(0.0_f64, |m, e| m.max(e.abs()));
        let away = (APART * (most + 2.0 * calm)).min(0.5);
        let range = [met.omega * (1.0 - away), met.omega * (1.0 + away)];
        let of = |omega: f64| -> Result<f64, ResponseError> {
            if stopped() {
                return Err(ResponseError::Stopped);
            }
            let weights = wheel.answer(omega)?;
            let one = |j: usize| swing(&at.moved_at(met.node, &wheel.sector(&weights, j)));
            Ok((0..sectors).map(one).fold(0.0, kangal_field::larger))
        };
        let step = 0.5 * least * met.omega;
        let (omega, swung) = largest(range, step, of).map_err(words)?;
        let factor = swung / met.swing;
        factors.push(factor);
        if worst.as_ref().is_none_or(|w| factor > w.factor) {
            worst = Some(Worst { factor, omega, off });
        }
    }
    let worst = worst.ok_or(AnalysisError::BadInput("the deviations of the sectors"))?;
    let wheel = solved(&worst.off)?;
    let weights = wheel.answer(worst.omega).map_err(words)?;
    let swung = |j: &usize| swing(&at.moved_at(met.node, &wheel.sector(&weights, *j)));
    let sector = (0..sectors)
        .max_by(|a, b| swung(a).total_cmp(&swung(b)))
        .unwrap_or(0);
    let shape = at.moved(&wheel.sector(&weights, sector));
    factors.sort_by(f64::total_cmp);
    Ok(UnequalAnswer {
        factors,
        sector,
        frequency: worst.omega / std::f64::consts::TAU,
        stress: of_motion(structure, meshed, &shape, watch)?,
        shape,
        deviations: worst.off,
    })
}
