// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which equations tell of the turbulence of a case, where it has any.

use crate::flow::onset::LayersTurn;
use kangal_flow::{Corrections, Turbulence};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eddies {
    /// Never laminar: whether it swirls at all says [`super::Stirred`].
    pub by: Turbulence,
    pub corrections: Corrections,
    /// Where the layers on bodies in a stream turn turbulent.
    pub turn: LayersTurn,
    /// A steady flow is computed again by other equations, to see how much hangs on them.
    pub compared: bool,
}

impl Default for Eddies {
    fn default() -> Eddies {
        Eddies {
            by: Turbulence::Sst,
            corrections: Corrections::default(),
            turn: LayersTurn::AtOnce,
            compared: false,
        }
    }
}
