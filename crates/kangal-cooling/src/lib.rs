// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cooling items by their numbers instead of their drawing
//! (docs/design/cooling-items.md): what each lets through to the air behind it.
//!
//! * [`Fan`]: a curve of pressure over flow, and where it meets a loss.
//! * [`Fins`]: a sink of plates, blown through or in still air.
//! * [`Foot`]: heat of a small chip that spreads in a plate.
//! * [`HeatPipe`]: its resistance, and the most heat it carries.
//! * [`Peltier`]: a cooler driven by a current.
//! * [`Core`]: the face of an exchanger that air passes unevenly.
//! * [`Part`]: a component as two resistances.
//!
//! What stands on a face ends as a [`Link`]: so many W for each K over one
//! temperature. No documents and no geometry. Units: W, K, m, s, Pa, kg, A, V.

mod exchanger;
mod fan;
mod fins;
mod foot;
mod part;
mod peltier;
mod pipe;

pub use exchanger::{Core, CoreHeat};
pub use fan::Fan;
pub use fins::{best_gap, Air, Blown, Fins, Still};
pub use foot::Foot;
pub use part::Part;
pub use peltier::{Peltier, Pumped};
pub use pipe::{hanging_wick, touching_wick, HeatPipe, Limits, PipeFluid, Wick};

/// Heat leaves a face through it as `conducts (T - around)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Link {
    /// W/K.
    pub conducts: f64,
    /// K; of an item with a source inside this is no place in it.
    pub around: f64,
}

impl Link {
    /// Through `resistance` K/W to `around`.
    pub fn through(resistance: f64, around: f64) -> Link {
        Link {
            conducts: 1.0 / resistance,
            around,
        }
    }

    /// How warm the face is while `heat` W leave it.
    pub fn face(&self, heat: f64) -> f64 {
        self.around + heat / self.conducts
    }
}

#[cfg(test)]
fn near(found: f64, known: f64, part: f64) {
    assert!(
        (found - known).abs() <= part * known.abs(),
        "{found} for {known}"
    );
}
