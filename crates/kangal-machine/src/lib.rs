// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electric machines: motors and generators computed in their section.
//!
//! * [`drawing`]: from the outlines of the drawn bodies to a [`Plan`]: which
//!   side turns, where the slots and the poles are, how much of it repeats.
//! * [`winding`]: which coil belongs to which phase.
//! * [`field`]: the field while the rotor stands at one angle.
//! * [`running`]: the rotor turned step by step: linkage, torque, losses.
//! * [`map`]: from that the whole range: best current, limits of the supply,
//!   efficiency.
//! * [`slant`], [`ends`]: what a slant and the wires outside the iron change.
//! * [`forces`]: what pulls the teeth, and a rotor off the middle.
//! * [`switched`]: the currents of a switched supply.
//! * [`cage`]: motors whose rotor is driven by currents of its slip.
//! * [`layout`]: a first drawing from what a machine has to do.
//! * [`wound_core`]: machines that stand still: chokes and transformers.
//!
//! Nothing here knows solids, documents or a window. **Units**: mm, s, V and
//! A; flux densities in V·s/mm² (one is 10⁶ T), torques in N·m, energies in J.
//! The axis is the origin and the plane is seen against it: angles rise to the
//! left.
//!
//! Design: `docs/design/machines.md`.

pub mod cage;
pub mod cut_edges;
pub mod drawing;
pub mod ends;
mod error;
pub mod field;
pub mod forces;
pub mod layout;
pub mod losses;
pub mod map;
pub mod running;
pub mod slant;
mod spread;
pub mod switched;
pub mod winding;
pub mod wound_core;

pub use error::MachineError;
pub use field::{Field, Filling, Law, Magnet, Plan, Region, State, PHASES};
pub use kangal_volmesh::flat::plane;
pub use plane::{Outline, P};
