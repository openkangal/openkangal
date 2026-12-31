// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a heat computation gives: the fields of all bodies one after the
//! other, as [`crate::structure::StructureResult`] has them
//! (docs/design/heat.md).

use crate::structure::BodyRange;
use crate::Extreme;
use glam::DVec3;
use kangal_field::FieldSeries;
use kangal_heat::{EnclosureFlow, Ended, Flows, HeatQuality, StepSummary, Switched};

/// The steady state, or one moment.
#[derive(Clone, Debug)]
pub struct HeatResult {
    pub nodes: Vec<DVec3>,
    pub skin: Vec<[u32; 3]>,
    pub bodies: Vec<BodyRange>,
    pub elements: usize,
    /// K, at the nodes.
    pub temperature: Vec<f64>,
    /// mW/mm², at the nodes: the mean of the elements of a body there.
    pub flux: Vec<DVec3>,
    pub highest: Extreme,
    pub lowest: Extreme,
    /// The largest flux.
    pub max_flux: Extreme,
    /// The heat through every condition, contact and bolt, mW.
    pub flows: Flows,
    /// How many times the equations were solved: 1 when nothing depends on
    /// the temperature.
    pub steps: usize,
    /// Of each switch the part of its loads that acts, or the share of the time
    /// it is on.
    pub shares: Vec<f64>,
    /// The lowest and the highest temperature outside each coat, K.
    pub outside: Vec<[f64; 2]>,
    /// The temperature (K) the stream of a condition leaves with.
    pub leaves: Vec<Option<f64>>,
    /// Balance, remainder, mesh at the critical places, steps, and a verdict.
    pub quality: HeatQuality,
    /// What the user should know, in words.
    pub notes: Vec<String>,
}

/// The temperatures over time.
#[derive(Clone, Debug)]
pub struct HeatSteps {
    pub nodes: Vec<DVec3>,
    pub skin: Vec<[u32; 3]>,
    pub bodies: Vec<BodyRange>,
    pub elements: usize,
    /// K, at the nodes, at the kept times.
    pub temperature: FieldSeries,
    /// Every computed step, the start included.
    pub steps: Vec<StepSummary>,
    /// The heat each condition and each source brought in until the end, and
    /// what the bodies took up, mJ.
    pub conditions: Vec<f64>,
    pub sources: Vec<f64>,
    pub enclosures: Vec<EnclosureFlow>,
    /// The heat of friction made in each contact, and of the current, mJ.
    pub rubbed: Vec<f64>,
    pub current: f64,
    pub stored: f64,
    /// How each switch went, and what ended the computation before its time.
    pub switches: Vec<Switched>,
    pub ended: Option<Ended>,
    /// At the end, as of a [`HeatResult`].
    pub outside: Vec<[f64; 2]>,
    pub leaves: Vec<Option<f64>>,
    /// Balance, remainder, mesh at the critical places, steps, and a verdict.
    pub quality: HeatQuality,
    /// What the user should know, in words.
    pub notes: Vec<String>,
}
