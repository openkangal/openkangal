// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat conduction in solid bodies, steady and over time, on meshes of
//! `kangal-field` with elements of any shape.
//!
//! A [`HeatModel`] holds meshed bodies, what acts on their faces (side sets
//! of the meshes), heat made inside them, and contacts and rods that pass
//! heat between them. [`steady`] gives the temperatures that stay as they
//! are, [`over_time`] how they get there. Nothing here knows geometry,
//! documents or a window. [`flat`] does the same for a slice of a long or a
//! round body; [`shapes`] has the elements one by one.
//!
//! **Units**: mm, s, K and mW, so conductivity is in mW/(mm·K), the same
//! number as in W/(m·K); a film coefficient in mW/(mm²·K) is a thousandth of
//! the number in W/(m²·K). Temperatures are absolute.
//!
//! Design: `docs/design/heat.md`.

mod acting;
pub mod adjoint;
mod air;
mod by_place;
mod check;
mod coat;
mod contact;
mod curve;
pub mod electric;
mod element;
mod equations;
mod error;
mod films;
pub mod flat;
mod flows;
mod front;
pub mod hand;
mod krylov;
mod level;
mod meeting;
mod mixed;
mod model;
mod natural;
mod over_time;
mod pattern;
mod pieces;
mod pressed;
mod quality;
mod radiation;
mod recover;
mod regulate;
mod result;
mod schedule;
mod settle;
pub mod shapes;
mod spot;
mod steady;
mod still;
mod stream;
mod surface;
mod switch;
mod system;

pub(crate) use kangal_field::vec3;

pub use by_place::PlaceField;
pub use coat::{Coat, Layer};
pub use curve::{Amount, Coefficient, Curve, Moment};
pub use error::HeatError;
pub use model::{
    Condition, Conductivity, Face, FaceAction, FilmField, Friction, HeatBody, HeatContact,
    HeatMaterial, HeatModel, HeatSource, Melting, Pass, Rod, RodEnd, Rubbing, Strength, Zone,
};
pub use natural::{Fluid, Surface};
pub use pieces::{linear_pieces, LinearPieces};
pub use pressed::{Between, Molecules, Pressed};
pub use quality::{Aspect, CriticalPlace, HeatQuality, StepQuality, Verdict};
pub use radiation::{sight, Enclosure, Mirror, Radiator, Shadows, Sight, Sighted};
pub use result::{
    Balance, ContactFlow, EnclosureFlow, Ended, Flows, HeatHistory, HeatState, Note, StepSummary,
    Switched,
};
pub use spot::Spot;
pub use stream::Stream;
pub use switch::{OnOff, Rule, Sensor, Switch};

/// 0 °C in K.
pub const ZERO_CELSIUS: f64 = 273.15;

/// The Stefan-Boltzmann constant, mW/(mm²·K⁴).
pub const STEFAN_BOLTZMANN: f64 = 5.670_374_419e-11;

/// How the equations are solved.
#[derive(Clone, Copy)]
pub struct SolveOptions<'a> {
    /// The temperatures have settled when none changes by more than this, K.
    pub settled: f64,
    /// How often the equations are solved for one state at most.
    pub rounds: usize,
    /// Models with up to this many nodes are solved by a factor, larger ones
    /// by iteration.
    pub direct_nodes: usize,
    /// Asked often; `true` ends the computation.
    pub stopped: &'a dyn Fn() -> bool,
}

impl Default for SolveOptions<'_> {
    fn default() -> Self {
        SolveOptions {
            settled: 1e-4,
            rounds: 50,
            direct_nodes: 30_000,
            stopped: &kangal_linsolve::never,
        }
    }
}

/// How a computation over time starts.
#[derive(Clone, Debug, PartialEq)]
pub enum Start {
    /// Everything has this temperature, K.
    Even(f64),
    /// K, at the nodes of each body.
    Given(Vec<Vec<f64>>),
    /// The steady state under what acts at time 0.
    Steady,
}

/// Which steps are kept.
#[derive(Clone, Debug, PartialEq)]
pub enum Keep {
    /// Every one.
    All,
    /// About this many, evenly spread over the time.
    Even(usize),
    /// The states at these times, s; the steps meet them exactly.
    At(Vec<f64>),
}

/// The size of the steps in time, s.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepSize {
    /// The error (K) one step may make; `None`: a thousandth of the
    /// temperatures' spread.
    pub accuracy: Option<f64>,
    /// `None`: in proportion to the elements and the end time.
    pub first: Option<f64>,
    pub smallest: Option<f64>,
    pub largest: Option<f64>,
}

/// A computation over time.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeSpan {
    /// It runs from 0 to here, s.
    pub end: f64,
    pub start: Start,
    pub size: StepSize,
    pub keep: Keep,
    pub ends: Ends,
}

/// What ends a computation over time before its time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ends {
    /// Nothing changes any more by more than this, K, however long it goes on.
    /// Not looked for while a load still changes with the time or switches.
    pub settled: Option<f64>,
    /// The warmest place reaches this temperature, K, from below or above.
    pub highest: Option<f64>,
}

/// The state that no longer changes, under what acts at time 0.
pub fn steady(model: &HeatModel, options: &SolveOptions) -> Result<HeatState, HeatError> {
    steady::steady(model, options)
}

/// The temperatures from time 0 to the end of `span`. `step` hears of every
/// step and ends the computation with `false`.
pub fn over_time(
    model: &HeatModel,
    span: &TimeSpan,
    options: &SolveOptions,
    step: &mut dyn FnMut(&StepSummary) -> bool,
) -> Result<HeatHistory, HeatError> {
    over_time::over_time(model, span, options, step)
}

/// The heat flux (mW/mm²) at the nodes of body `body` with `temperature` at
/// its nodes, for a state of a history.
pub fn flux(
    model: &HeatModel,
    body: usize,
    temperature: &[f64],
) -> Result<Vec<[f64; 3]>, HeatError> {
    let body = (model.bodies.get(body)).ok_or(HeatError::BadReference("a body".into()))?;
    if temperature.len() != body.mesh.nodes.len() {
        return Err(HeatError::BadValue("the number of temperatures".into()));
    }
    Ok(recover::node_flux(body, temperature))
}
