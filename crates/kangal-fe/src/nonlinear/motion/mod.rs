// SPDX-License-Identifier: AGPL-3.0-or-later
//! Motion over time with large displacement, plastic flow and rubber. Every
//! step solves for balance with the forces of the mass, so it may be as long
//! as the motion allows: for events of some milliseconds and longer. Shorter
//! ones, and bodies that hit each other, belong to `kangal-impact`.
//!
//! The stages of the [`Study`] are the static start (preload); the time
//! begins from the state they end in. Without stages the bodies begin without
//! load, and need no supports.
//!
//! ```text
//! study.stages   Bolts tightened, pressure on        static
//! motion         pressure falls to nothing in 1 ms   over time
//! ```
//!
//! * `way.rs`: the steps and how long each is.
//! * `clock.rs`: the tables of the factors over time.
//! * `result.rs`: what comes out.
//!
//! Design: `docs/design/nonlinear.md`, "Motion".

mod clock;
mod result;
#[cfg(test)]
mod tests;
mod way;

pub use result::{MotionOutcome, MotionPoint, Work};
pub use way::run;

#[cfg(doc)]
use super::Study;

/// A factor over the time: points `[time, factor]` by rising time, straight
/// between them and even after the last. Two points at one time make a jump.
/// An empty table keeps the factor the static start ended with.
pub type Table = Vec<[f64; 2]>;

/// What happens over time.
#[derive(Clone, Debug)]
pub struct Motion {
    /// When it ends, s; it begins at 0.
    pub end: f64,
    /// One per body.
    pub densities: Vec<f64>,
    /// The factor of each load set; may be shorter: the others stay.
    pub loads: Vec<Table>,
    /// The factor of the displacements the supports ask for.
    pub moved: Table,
    /// The speed of each body at the start; may be empty.
    pub velocities: Vec<[f64; 3]>,
    /// A force against the speed of `damping` times the mass, 1/s.
    pub damping: f64,
    /// 0 to 1/3: how much the method calms the shortest vibrations, which the
    /// mesh does not carry rightly. Longer ones keep nearly all their energy.
    pub calming: f64,
    /// The longest step, s; `None`: a twentieth of the time.
    pub longest: Option<f64>,
    /// The error of one step, as a part of how far things have moved.
    pub error: f64,
    /// States kept over the time, about evenly; the last one always.
    pub frames: usize,
}

impl Motion {
    /// The factors stay as the static start left them.
    pub fn until(end: f64, densities: Vec<f64>) -> Motion {
        Motion {
            end,
            densities,
            loads: Vec::new(),
            moved: Vec::new(),
            velocities: Vec::new(),
            damping: 0.0,
            calming: 0.05,
            longest: None,
            error: 1e-3,
            frames: 20,
        }
    }
}
