// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wheel at one speed: what stands, and the reduced equations of what
//! swings.

use super::super::check::density;
use super::super::linear::{loaded_error, options};
use super::super::shaken::words;
use super::super::wheel::{compute_wheel_on, Made, UNSTABLE};
use super::super::{Structure, WheelPlan};
use super::force::Forces;
use super::stream::Blown;
use super::ResponsePlan;
use crate::compute::start;
use crate::frequency::TONNE_PER_MM3;
use crate::{AnalysisError, Meshed, Stage, Watch};
use glam::DVec3;
use kangal_fe::loaded::{wave_strain, wave_turning, wheel_waves, WheelRequest, WheelWave};
use kangal_response::round::{driven, ways, Driven, RoundModel, Wave};
use kangal_response::Complex;
use std::f64::consts::TAU;

/// A wave as it swings when it is left to itself: with the damping, the
/// stream and the forces of the turning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnWave {
    pub diameters: usize,
    /// 1: it runs with the turning, -1: against it, 0: it stands.
    pub runs: i8,
    /// Its number among those with these waves, from 1.
    pub number: usize,
    /// Hz.
    pub frequency: f64,
    /// A part of the critical one; below zero its swing grows by itself.
    pub damping: f64,
}

pub(super) struct AtSpeed {
    /// rad/s.
    pub speed: f64,
    pub waves: Vec<WheelWave>,
    pub model: RoundModel,
    /// The order and its force on every wave.
    pub forces: Vec<(usize, Vec<Complex>)>,
    pub standing: Vec<[f64; 6]>,
    pub displacement: Vec<DVec3>,
    pub remainder: f64,
    /// All waves both ways round; empty when nothing but the even damping
    /// acts on them.
    pub own: Vec<OwnWave>,
    /// Some strips swing too fast for the stream they are in.
    pub left_out: bool,
}

/// 1: `d` runs with the turning, -1: against it, 0: it stands.
pub(super) fn runs(d: Driven, sectors: usize) -> i8 {
    match d.diameters {
        0 => 0,
        h if 2 * h == sectors => 0,
        _ if d.back => 1,
        _ => -1,
    }
}

impl AtSpeed {
    pub fn new(
        structure: &Structure,
        meshed: &Meshed,
        plan: &ResponsePlan,
        blown: &Blown,
        speed: f64,
        watch: &mut Watch,
    ) -> Result<AtSpeed, AnalysisError> {
        let wheel = WheelPlan {
            speed,
            ..plan.wheel.clone()
        };
        let warm = structure.bodies.iter().any(|b| b.by_place.is_some());
        let strained = speed > 0.0 || !wheel.loads.is_empty() || warm;
        let state = match strained {
            true => Some(compute_wheel_on(structure, meshed, &wheel, watch)?),
            false => {
                start(watch, Stage::Solve)?;
                None
            }
        };
        let made = Made::new(structure, meshed, &wheel)?;
        let sector = made.sector();
        let count = wheel.sectors;
        let orders = plan.orders();
        let diameters: Vec<usize> = match plan.deviations.is_some() || !blown.is_none() {
            true => (0..=count / 2).collect(),
            false => {
                let of = orders.iter().map(|o| driven(*o, count).diameters);
                let own: std::collections::BTreeSet<usize> = of.collect();
                own.into_iter().collect()
            }
        };
        let request = WheelRequest {
            density: density(&structure.bodies[0], "its frequencies")? * TONNE_PER_MM3,
            count: plan.modes,
            diameters: &diameters,
            stress: state.as_ref().map(|s| &s.state),
            speed,
        };
        let failed = |e| loaded_error(e, UNSTABLE);
        let options = options(&watch.stopped);
        let waves = wheel_waves(sector, &request, &options).map_err(failed)?;
        let turning = match speed > 0.0 {
            true => wave_turning(sector, &waves, &request, &options).map_err(failed)?,
            false => Vec::new(),
        };
        let elastic = match plan.deviations.is_some() {
            true => wave_strain(sector, &waves, &options).map_err(failed)?,
            false => Vec::new(),
        };
        let forces = Forces::new(structure, meshed, &wheel, &plan.around)?;
        let on = |&o: &usize| (o, forces.on_waves(o, &waves, driven(o, count).back));
        let left = waves
            .iter()
            .map(|w| w.remainder)
            .fold(0.0, kangal_field::larger);
        let nodes = meshed.mesh.nodes.len();
        let mut out = AtSpeed {
            own: Vec::new(),
            left_out: false,
            speed,
            forces: orders.iter().map(on).collect(),
            model: RoundModel {
                count,
                waves: (waves.iter())
                    .map(|w| Wave {
                        diameters: w.diameters,
                        omega2: w.omega2,
                    })
                    .collect(),
                turning: (turning.into_iter())
                    .map(|[re, im]| Complex::new(re, im))
                    .collect(),
                elastic,
                damping: plan.damping,
                stream: Default::default(),
            },
            waves,
            remainder: state.as_ref().map_or(left, |s| s.remainder.max(left)),
            standing: (state.as_ref()).map_or_else(|| vec![[0.0; 6]; nodes], |s| s.stress.clone()),
            displacement: state.map_or_else(|| vec![DVec3::ZERO; nodes], |s| s.displacement),
        };
        if !blown.is_none() {
            out.settle(blown, watch)?;
        }
        Ok(out)
    }

    /// Finds how every wave swings by itself.
    fn settle(&mut self, blown: &Blown, watch: &Watch) -> Result<(), AnalysisError> {
        let (model, left_out) = self.model_at(blown, self.speed, None, watch)?;
        for d in self.ways() {
            let found = model.own(d).map_err(words)?;
            self.own
                .extend(found.iter().enumerate().map(|(i, o)| OwnWave {
                    diameters: d.diameters,
                    runs: runs(d, model.count),
                    number: i + 1,
                    frequency: o.omega / TAU,
                    damping: o.damping,
                }));
        }
        self.left_out = left_out;
        Ok(())
    }

    /// The waves computed, each the ways it can run.
    fn ways(&self) -> Vec<Driven> {
        let own: std::collections::BTreeSet<usize> =
            self.model.waves.iter().map(|w| w.diameters).collect();
        let count = self.model.count;
        own.into_iter().flat_map(|d| ways(d, count)).collect()
    }

    /// The model with the shapes of this speed in the stream of `speed`, for
    /// the waves `only` (then without the products unequal sectors need) or
    /// for all; true: strips were left out.
    pub fn model_at(
        &self,
        blown: &Blown,
        speed: f64,
        only: Option<Driven>,
        watch: &Watch,
    ) -> Result<(RoundModel, bool), AnalysisError> {
        let n = self.model.waves.len();
        let mut model = match only {
            Some(_) => RoundModel {
                count: self.model.count,
                waves: self.model.waves.clone(),
                turning: self.model.turning.clone(),
                elastic: Vec::new(),
                damping: self.model.damping,
                stream: Default::default(),
            },
            None => self.model.clone(),
        };
        if blown.is_none() {
            return Ok((model, false));
        }
        let mut left_out = false;
        let mut stream = [vec![Complex::ZERO; n * n], vec![Complex::ZERO; n * n]];
        for d in only.map_or_else(|| self.ways(), |d| vec![d]) {
            if (watch.stopped)() {
                return Err(AnalysisError::Stopped);
            }
            let block = model.block(d);
            let (own, beyond) = blown.on(&model, &self.waves, d, speed)?;
            left_out |= beyond;
            for (i, a) in block.iter().enumerate() {
                for (j, b) in block.iter().enumerate() {
                    stream[usize::from(d.back)][a * n + b] = own[i * block.len() + j];
                }
            }
        }
        model.stream = stream;
        Ok((model, left_out))
    }

    /// The force of `order` on every wave.
    pub fn force(&self, order: usize) -> &[Complex] {
        let own = self.forces.iter().find(|f| f.0 == order);
        own.map_or(&[], |f| &f.1)
    }

    /// The displacement of the sector when its waves have these weights, one
    /// for the real part of each shape and one for the imaginary one.
    pub fn moved(&self, weights: &[[Complex; 2]]) -> [Vec<DVec3>; 2] {
        let nodes = self.displacement.len();
        let mut out = [vec![DVec3::ZERO; nodes], vec![DVec3::ZERO; nodes]];
        for (wave, [on_re, on_im]) in self.waves.iter().zip(weights) {
            for (shape, w) in [(&wave.re, on_re), (&wave.im, on_im)] {
                if *w == Complex::ZERO {
                    continue;
                }
                for (n, u) in shape.chunks_exact(3).enumerate() {
                    let u = DVec3::from_slice(u);
                    out[0][n] += u * w.re;
                    out[1][n] += u * w.im;
                }
            }
        }
        out
    }

    /// The parts of [`AtSpeed::moved`] at one node.
    pub fn moved_at(&self, node: usize, weights: &[[Complex; 2]]) -> [Complex; 3] {
        let mut out = [Complex::ZERO; 3];
        for (wave, [on_re, on_im]) in self.waves.iter().zip(weights) {
            for (k, out) in out.iter_mut().enumerate() {
                *out += *on_re * wave.re[3 * node + k] + *on_im * wave.im[3 * node + k];
            }
        }
        out
    }
}
