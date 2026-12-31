// SPDX-License-Identifier: AGPL-3.0-or-later
//! Paths over free forms, three axes, from one side (docs/design/
//! tool-paths-forms.md). Everything goes by one question: how low may the tip of
//! a cutter come at a place without going into the part?
//!
//! - [`cutter`]: a disc with a rounded rim; [`skin`]: the part, and the answer.
//! - [`ridge`]: what a ball leaves standing between two lines, by formula.
//! - [`contour`]: where the tool is free at a height.
//! - [`rough`]: layer by layer; [`finish`]: by lines and by height.
//! - [`chain`]: from ways to moves.
//! - [`stock`]: the raw piece, cut by cutters of any form.
//! - [`check`]: does the cutter go into the part? [`holder`]: does its holder?
//! - [`reach`]: how far the cutter must stand out of its holder.
//! - [`split`]: flat places by lines, steep ones by height.
//! - [`leftover`]: only where a larger cutter left something.
//! - [`stretches`]: the parts of ways where something holds.
//! - [`traced`]: along inner corners.
//!
//! Lines lie at an even distance; how deep the cutter is in the metal is not
//! looked at.

pub mod chain;
pub mod check;
pub mod contour;
pub mod cutter;
pub mod finish;
pub mod holder;
pub mod leftover;
pub mod reach;
pub mod ridge;
pub mod rough;
pub mod skin;
pub mod split;
pub mod stock;
pub mod stretches;
pub mod traced;

#[cfg(test)]
mod tests;
