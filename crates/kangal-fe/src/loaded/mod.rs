// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies about the state a structure stands in: how much more load makes it
//! buckle, how it vibrates under load or while it turns, and what a sector of
//! a wheel says about the whole.
//!
//! * `subject.rs`: the structure, one part or several joined ones.
//! * `parts.rs`: matrices with one block per pair of nodes, added to the
//!   stiffness: of the stress, of the turning.
//! * `assembled.rs`: the equations without what is held, and their solution.
//! * `signed.rs`: the eigenvalues at both ends, for loads that press here and
//!   pull there.
//! * `buckling.rs`, `modes.rs`, `whirl.rs`: the studies.
//! * `basis.rs`: what a response by modes needs; `free.rs`: what nothing
//!   holds.
//! * `swinging.rs`: the equations themselves, for a structure that swings
//!   together with a fluid.
//! * `full.rs`: the equations with dampers and losses, whole.
//! * `squeal.rs`: small motions while faces slide on each other.
//! * `marching.rs`: the same followed over time, for a fluid that goes the steps with it.
//! * `following.rs`: what a pressure that turns with its face adds.
//! * `sector.rs`, `wheel.rs`: a wheel on one of its sectors; `sector_stress.rs`:
//!   the stress there, with the neighbours counted; `waves.rs`: what its
//!   forced answer needs; `unlike.rs`: loads that differ from sector to sector.
//!
//! The loads keep their direction when the structure moves, but for the
//! pressures a [`BucklingRequest`] names and the pull of a turning. Design: `docs/design/loaded-states.md`.

mod assembled;
mod basis;
mod buckling;
mod error;
mod following;
mod free;
mod full;
mod marching;
mod modes;
mod parts;
mod sector;
mod sector_stress;
pub mod signed;
mod squeal;
mod subject;
mod swinging;
mod unlike;
mod waves;
mod wheel;
mod whirl;

use crate::Prestress;

pub use basis::{modal_basis, ModalBasis, Push, Pushed};
pub use buckling::{buckling, lower_buckling, Buckling, BucklingMode, BucklingRequest};
pub use error::LoadedError;
pub use following::{turned_side, Following};
pub use full::{FullAnswer, FullEquations, FullRequest, Stiff};
pub use marching::{Marching, Weights};
pub use modes::{loaded_modes, LoadedMode, LoadedModes, LoadedRequest, Turning};
pub use sector::{of_piece, Sector};
pub use sector_stress::sector_stress;
pub use squeal::{squeals, Drag, Rubs, Squeal, SquealRequest};
pub use subject::Subject;
pub use swinging::Swinging;
pub use unlike::{unlike_state, SectorLoad, UnlikeState};
pub use waves::{wave_strain, wave_turning, wheel_waves, WheelWave};
pub use wheel::{
    driven_diameter, wheel_buckling, wheel_modes, wheel_state, SectorState, WheelBuckle,
    WheelBuckling, WheelMode, WheelRequest,
};
pub use whirl::{Coriolis, Whirl};
