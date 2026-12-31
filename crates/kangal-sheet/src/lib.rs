// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin sheet that is followed in small steps: the triangle without turning
//! unknowns ([`Patch`]), what a point through its thickness answers
//! ([`answer`]), metal that yields and hardens ([`Metal`], [`YieldLaw`]), and
//! the hinge along a drawn fold ([`Hinge`]) and the joint of a wall that ends on
//! another one ([`Joint`]). Sheet forming and blows on thin
//! parts both rest on it (docs/design/sheet-forming.md,
//! docs/design/walls-in-a-blow.md).
//!
//! Units: mm, N, s, MPa, t (density in t/mm³), or any that go together.

mod error;
mod hinge;
mod joint;
mod layer;
mod metal;
mod patch;
mod yielding;

#[cfg(test)]
mod patch_tests;

pub use error::SheetError;
pub use hinge::{Hinge, Turned};
pub use joint::{Handed, Joint};
pub use layer::{answer, major_minor, Answer, Memory};
pub use metal::Metal;
pub use patch::{Lost, Patch, Pushed};
pub use yielding::{Directions, YieldLaw};
