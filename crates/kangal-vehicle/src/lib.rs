// SPDX-License-Identifier: AGPL-3.0-or-later
//! A road or rail vehicle over a course of speed (docs/design/vehicles.md).
//! The course is met exactly and everything follows backward from the wheels:
//! brakes, drive, battery or engine. What a limit does not allow is an error
//! with its time. SI units, no documents, no window.
//!
//! * [`Road`]: the force at the wheels, exact work over a piece of the course,
//!   coasting.
//! * [`over`]: a drive over the course.
//! * `shared.rs`: how battery and engine share the work.

mod road;
mod run;
mod shared;

pub use road::{Coasted, Road, Work};
pub use run::{over, Asked, Battery, Drive, Engine, Ran, Source};
pub use shared::share;

/// Why a course cannot be driven or is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VehicleError(pub String);

impl VehicleError {
    pub(crate) fn told<T>(why: impl Into<String>) -> Result<T, VehicleError> {
        Err(VehicleError(why.into()))
    }
}

impl std::fmt::Display for VehicleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for VehicleError {}
