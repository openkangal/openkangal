// SPDX-License-Identifier: AGPL-3.0-or-later
//! A liquid with a free surface, divided into parcels that carry their mass
//! along (smoothed particles: J. J. Monaghan, Simulating free surface flows
//! with SPH, J. Comput. Phys. 110 (1994)). It is a little compressible, so
//! that its pressure follows from its density; a density correction takes the
//! noise away; walls count as filled half spaces.
//!
//! 1. A [`Study`] has the liquid, the walls, what is there at the start and
//!    what comes in.
//! 2. [`estimated`] says how long it will take and what it needs.
//! 3. [`run`] follows it and gives an [`Outcome`].
//!
//! Left out: surface tension, air, and heat. A pull between parcels made drops
//! that swung more than twice as fast as they should at the sizes that can be
//! afforded, so there is none (see the design note).

mod estimate;
mod held;
mod inflow;
mod kernel;
mod loose;
mod near;
mod outcome;
mod rates;
mod run;
mod study;

pub use estimate::{estimated, Estimate};
pub use inflow::Inflow;
pub use outcome::{Frame, Outcome, Sample, Seen};
pub use run::run;
pub use study::{Liquid, Now, Settings, Study};
