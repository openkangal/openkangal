// SPDX-License-Identifier: AGPL-3.0-or-later
//! Material values for every kind of analysis, with units, tables and sources
//! (docs/design/material-data.md).
//!
//! A [`Material`] holds values by physics. Each [`Value`] is a constant or a
//! table over temperature, in the unit it was typed in, with its source and a
//! quality mark. What is not given stays "not given": asking for it is an
//! error that names it, never a zero.
//!
//! **Units.** Every function that evaluates takes temperatures in kelvin and
//! answers in mm, N, MPa, s, K, kg ([`unit::Dimension`] lists them). Mass in kg
//! is not the consistent mass of mm-N-s: an engine that adds inertia forces to
//! stiffness needs [`Material::mass_density_at`] (tonne/mm³).
//!
//! Stress and strain use the order `xx yy zz yz xz xy` with engineering shear.

pub mod along;
pub mod assign;
pub mod basic;
mod boiling_water;
pub mod builtin;
pub mod check;
pub mod cracks;
pub mod csv;
pub mod curve;
pub mod damping;
pub mod elastic;
pub mod error;
pub mod evaluate;
pub mod expansion;
pub mod fluid;
pub mod frame;
pub mod given;
pub mod grid;
pub mod laws;
pub mod library;
pub mod lists;
pub mod material;
pub mod melt;
mod nature;
mod needs;
pub mod property;
pub mod real;
pub mod sets;
pub mod slot;
pub mod special;
pub mod table;
pub mod unit;
pub mod value;
mod vapour;

#[cfg(test)]
mod along_tests;
#[cfg(test)]
mod builtin_magnetic_tests;
#[cfg(test)]
mod builtin_marks_tests;
#[cfg(test)]
mod builtin_tests;
#[cfg(test)]
mod check_tests;
#[cfg(test)]
mod cracks_tests;
#[cfg(test)]
mod creep_tests;
#[cfg(test)]
mod csv_tests;
#[cfg(test)]
mod curve_tests;
#[cfg(test)]
mod elastic_tests;
#[cfg(test)]
mod fluid_tests;
#[cfg(test)]
mod grid_tests;
#[cfg(test)]
mod laws_tests;
#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod needs_tests;
#[cfg(test)]
mod slot_tests;
#[cfg(test)]
mod special_tests;
#[cfg(test)]
mod table_tests;
#[cfg(test)]
mod unit_tests;

pub use along::StrengthAlongAt;
pub use assign::{Assignment, BodyReadiness, MaterialUse};
pub use basic::BasicValues;
pub use boiling_water::{boiling_water, water_boiling_under, BoilingWater};
pub use check::{Doubt, Finding, Problem};
pub use cracks::CrackGrowthAt;
pub use curve::{
    CreepRupture, FluxPart, Magnetization, MasterCurve, RuptureTests, SnCurves, StressStrain,
};
pub use damping::Damping;
pub use elastic::{Elasticity, Orthotropic};
pub use error::{DataError, PropertyError};
pub use expansion::{Expansion, ExpansionKind};
pub use fluid::{FluidState, ATMOSPHERE};
pub use frame::Frame;
pub use grid::{Beside, Grid, GridData, GridValue};
pub use laws::{
    CordsAt, CreepRateAt, CyclicCurveAt, FastFlowAt, RelaxationAt, RubberAt, StrainLifeAt,
};
pub use library::Library;
pub use lists::{Fitness, FrictionPair, Process, ProcessFit};
pub use material::{Family, Material};
pub use melt::{MeltFlowAt, MeltVolumeAt};
pub use needs::{Extra, Needs, Note, Readiness, StudyKind, TemperatureRange};
pub use property::Property;
pub use sets::{
    CrackGrowth, CreepRate, CyclicCurve, FastFlow, Hardness, MeltFlow, MeltVolume, Relaxation,
    Rubber, StrainLife, StrengthAlong, Sutherland,
};
pub use slot::{Slot, SlotError};
pub use special::{LawKind, LawNumber, SpecialLaw, SpecialLawAt};
pub use table::{Interpolation, Outside, Table};
pub use unit::{Dimension, TemperatureUnit, Unit};
pub use value::{is_to_check, Data, Directional, Quality, Value, TO_CHECK};
pub use vapour::water_vapour_pressure;

/// 20 °C in kelvin: the temperature a study without temperatures works at.
pub const ROOM_TEMPERATURE: f64 = 293.15;
