// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rotor dynamics: a turning shaft with discs on bearings.
//!
//! A [`Rotor`] is a row of beams along its axis with rigid discs and
//! bearings, each a spring and a damper that may couple the two directions
//! and change with the speed. It bends in two planes, and the turning couples
//! them (gyroscopic moments):
//!
//! * [`Rotor::whirls`]: how it whirls at one speed: frequencies, with or
//!   against the turning, dying out or growing;
//! * [`Rotor::campbell`]: the same over the speed, the critical speeds for
//!   each engine order and the speed from which it is not stable;
//! * [`Rotor::unbalance`]: how far it whirls and what the bearings carry when
//!   masses are off their centres;
//! * [`Rotor::critical_map`]: the critical speeds over the stiffness of the
//!   bearings;
//! * [`Rotor::run_up`]: how it swings while its speed changes.
//!
//! [`UnevenRotor`]: one whose shaft is not round, seen from the shaft.
//! Its bearings stand on the ground, or on a [`Housing`] that moves too.
//!
//! [`ShaftLine`]: a line of discs that twists about its axis instead.
//!
//! [`burst`]: the speed at which a turning body yields and bursts.
//!
//! Seen from outside, not from the shaft; the axis is z, `x` and `y` lie
//! across it, the turning goes from `x` to `y`. Any consistent units; speeds
//! and frequencies in rad/s. Design: `docs/design/rotor-dynamics.md`.

mod beam;
pub mod burst;
mod campbell;
mod error;
mod housing;
mod interference;
mod map;
mod matrices;
mod rotor;
mod run_up;
mod torsion;
mod unbalance;
mod uneven;
mod whirl;

pub use campbell::{Campbell, Critical, LinePoint};
pub use error::RotorError;
pub use housing::Housing;
pub use interference::{driven_diameter, interferences, DiameterLine, Interference};
pub use rotor::{permitted_offset, Bearing, BearingPoint, Disc, Rotor, ShaftPiece};
pub use run_up::{Blow, Passage, RunUp, Shaken, Stretch};
pub use torsion::{Coupled, LineDisc, LineLink, ShaftLine, SwingingTorque, TwistMode, Twisted};
pub use unbalance::{Orbit, Unbalance, Whirled};
pub use uneven::{Band, OutOfRound, Sagging, UnevenRotor};
pub use whirl::Whirl;
