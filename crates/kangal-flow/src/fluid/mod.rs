// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fluids that change (docs/design/fluids-that-change.md): with their temperature, with how
//! fast they are sheared, and from one passage to the next.

mod apart;
mod follow;
mod kind;
mod shear;
mod warm;

pub use kind::{Changes, Other, Shifts, Swells};
pub use shear::Shear;
pub use warm::OverTemperature;

pub(crate) use apart::Fluids;
pub(crate) use follow::{follow, thin, Now};
pub(crate) use kind::Kind;
pub(crate) use shear::rate;

#[cfg(test)]
#[path = "../fluid_tests.rs"]
mod tests;
