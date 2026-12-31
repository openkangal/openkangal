// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a wheel cannot be built.

use kangal_kernel::revolve::RevolveError;
use kangal_kernel::Defect;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum WheelError {
    /// A value out of its range, by name.
    BadValue(&'static str),
    /// The root fillet finds no place between the blade and a wall.
    Fillet,
    /// The tip line runs below the blade's foot or off the blade.
    Tip,
    /// A blade's foot runs over the front or back edge of the hub or ring.
    OverEdge,
    /// Neighbouring blades (with their fillets) run into each other.
    BladesTouch,
    /// The noses take more than the whole blade.
    Noses,
    /// The outline of the hub or the ring cannot be turned.
    Outline(RevolveError),
    /// Two bodies cannot be joined or cut.
    Joining(String),
    /// The faces do not close to a valid solid.
    Invalid(Vec<Defect>),
}

impl fmt::Display for WheelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WheelError::BadValue(what) => {
                write!(f, "the value of {} cannot be used", what.replace('_', " "))
            }
            WheelError::Fillet => write!(
                f,
                "the fillet at the root finds no place between the blade and a wall"
            ),
            WheelError::Tip => write!(
                f,
                "the tip runs below the foot of the blade or off the blade"
            ),
            WheelError::OverEdge => write!(
                f,
                "the foot of a blade runs over the edge of the hub or the ring"
            ),
            WheelError::BladesTouch => write!(f, "neighbouring blades run into each other"),
            WheelError::Noses => write!(f, "the round edges take more than the whole blade"),
            WheelError::Outline(e) => write!(f, "the hub or the ring cannot be turned: {e}"),
            WheelError::Joining(why) => write!(f, "two bodies cannot be joined or cut: {why}"),
            WheelError::Invalid(d) => {
                let why = kangal_kernel::check::said(d);
                write!(f, "the faces do not close to a solid: {why}")
            }
        }
    }
}

impl std::error::Error for WheelError {}
