// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet forming (docs/design/sheet-forming.md).
//!
//! * [`form()`]: a flat blank between a punch, a die and a blank holder, all
//!   rigid, followed step by step; then trimmed and let go ([`Plan`]).
//!   [`follow`] takes it through several presses ([`Course`]), with beads and cuts.
//! * [`correct`]: tools moved until the part that comes out of them fits.
//! * [`flatten`]: the blank a finished shape was made of, in one step.
//! * [`limits`]: how near the strains are to necking.
//!
//! The sheet is triangles without turning unknowns ([`kangal_sheet::Patch`]): the bending of
//! a triangle follows from its neighbours. Metal yields after Hill or after
//! Barlat and others ([`YieldLaw`]).
//!
//! Units: mm, N, s, MPa, t (density in t/mm³). Everything is in the frame of
//! the blank: it lies at z = 0 and the punch moves along +z. No documents and
//! no geometry kernel.

mod bead;
mod correct;
mod course;
mod cut;
mod error;
mod fit;
pub mod flatten;
pub mod limits;
mod parallel;
mod press;
mod relax;
mod result;
mod sheet;
mod start;
mod study;
mod tool;
mod weight;

#[cfg(test)]
mod course_tests;
#[cfg(test)]
mod cup_tests;
#[cfg(test)]
mod flatten_tests;
#[cfg(test)]
mod patch_tests;
#[cfg(test)]
mod shapes;
#[cfg(test)]
mod tool_tests;
#[cfg(test)]
mod yielding_tests;

pub use bead::{bead_hold, Bead};
pub use correct::{correct, Corrected, Round, Wish};
pub use course::{follow, form, Course, Stage};
pub use cut::Cut;
pub use error::FormingError;
pub use flatten::{flatten, Flattened};
pub use kangal_sheet::{Directions, Metal, YieldLaw};
pub use result::{Done, Formed, Released, Shape, Sunk};
pub use study::{Blank, Mirror, Plan, Role, Tool};
