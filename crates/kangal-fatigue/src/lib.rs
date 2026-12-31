// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fatigue from the stress fields of static cases (docs/design/fatigue.md).
//!
//! [`compute`] takes a [`FatigueCase`]: the stress tensors of one or more
//! static cases at the same nodes, a [`Loading`] that says how they come and
//! go, a [`Measure`] that makes one number of a tensor and a [`Strength`],
//! stress life or strain life. It gives life, damage and safety at each node.
//!
//! - [`rainflow`]: the closed cycles of a history; [`RainflowMatrix`].
//! - [`Event`], [`Meeting`]: histories that come so often each, and what they
//!   do to each other.
//! - [`notch`]: sharp notches by the stress a little below the skin.
//! - [`SnCurve`]: cycles over stress, from a material, a slope, a class of
//!   weld ([`weld`]) or estimated from the tensile strength ([`estimate`]).
//! - [`MeanStress`]: what the mean stress of a cycle changes.
//! - [`Factors`]: surface, size and reliability.
//! - [`StrainLife`]: local strains after Neuber, life after Coffin and Manson.
//! - [`creep`]: rupture and strain of hot parts, creep and fatigue together
//!   over a mission.
//! - [`random_damage`]: life under a random vibration, also with a sine in it;
//!   [`swept_damage`]: under a sine that runs through a range of frequencies.
//! - [`judge_quality`]: what an error of the stresses does to the life;
//!   [`hand`]: formulas to check a result with.
//! - [`haigh_line`], [`node_cycles`], [`counted`], [`sensitivity`]: data for
//!   diagrams; [`turning`]: how far the directions of the stress turn.
//!
//! No document, no names, no user interface. Stresses are in MPa, tensors
//! have the order `xx yy zz yz xz xy`; life is counted in repeats of the
//! loading.

mod bands;
mod case;
pub mod creep;
mod curve;
mod diagram;
mod error;
pub mod estimate;
mod events;
mod factors;
pub mod hand;
mod history;
mod judge;
mod line;
mod loading;
mod matrix;
mod mean;
mod measure;
pub mod notch;
mod plane;
mod quality;
pub mod rainflow;
mod random;
mod ratio_curves;
mod result;
mod safety;
mod strain;
mod strength;
mod turning;
pub mod weld;

#[cfg(test)]
mod curve_tests;
#[cfg(test)]
mod mean_tests;
#[cfg(test)]
mod rainflow_tests;
#[cfg(test)]
mod strain_tests;

pub use bands::{swept_cycles, swept_damage, Dirlik, SweptSine, SLOPES};
pub use case::{compute, FatigueCase, Overload};
pub use curve::{Below, SnCurve};
pub use diagram::{
    counted, haigh_line, node_cycles, sensitivity, worst_meeting, Counted, HaighPoint, Sensitivity,
    WorstMeeting,
};
pub use error::FatigueError;
pub use events::{Event, Meeting};
pub use factors::{Factors, Reliability, Surface};
pub use loading::{Block, Loading};
pub use matrix::RainflowMatrix;
pub use mean::MeanStress;
pub use measure::Measure;
pub use quality::{judge_quality, Quality, Verdict};
pub use rainflow::Cycle;
pub use random::{
    random_damage, rayleigh, wirsching_light, Count, RandomCycles, RandomDamage, RandomStress, Sine,
};
pub use result::{FatigueResult, Note, State, Worst};
pub use strain::{StrainLife, StrainMean};
pub use strength::{Strength, StressLife};
pub use turning::turning;
