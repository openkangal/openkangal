// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks that take numbers and give numbers.

mod bent;
mod controller;
mod delay;
mod digital;
mod electric;
mod history;
mod magnets;
mod maths;
mod sensor;
mod sources;
mod switching;

pub use bent::Bent;
pub use controller::{Controller, SampledController};
pub use delay::Delay;
pub use digital::{Counter, Digits, Latch, Pair};
pub use electric::{Fuse, SolarCell, StoreCapacitor, Wire};
pub use history::{Integral, Transfer};
pub use magnets::{pull_of_gap, IronMemory, Pull, PullMagnet};
pub use maths::{Function, Product, Through, Weighted};
pub use sensor::Sensor;
pub use sources::{Course, Pulses, Sine, Step};
pub use switching::{Compare, Hold, Logic, Relay, Switch};

/// Of beats `every` seconds from 0 on: the last one at `t`.
pub(crate) fn beat(t: f64, every: f64) -> f64 {
    (t / every + 1e-6).floor()
}

/// The time of the beat behind it.
pub(crate) fn next_beat(t: f64, every: f64) -> f64 {
    (beat(t, every) + 1.0) * every
}

/// Yes is 1 and no is 0.
pub(crate) fn number(yes: bool) -> f64 {
    f64::from(u8::from(yes))
}
