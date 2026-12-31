// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stress through a wall, split into its mean, its bending and the rest,
//! held against the limits a person or a firm writes into a file
//! (docs/design/wall-limits.md).
//!
//! * [`Rules`]: the file, with strengths by material and warmth, kinds of
//!   case, checks and sums of loads.
//! * [`judge`]: forms the sums, makes one number of each and holds it against
//!   its limit.
//!
//! The program brings no limits of a published rule: they are the user's.
//! Stresses in MPa in the axes of the wall: x through it, y and z in it, in
//! the order xx, yy, zz, yz, xz, xy.

mod judge;
mod rules;

pub use judge::{judge, missing_groups, Formula, Found, JudgeError, LoadCase, Names, Wall};
pub use rules::{
    Bending, Case, Check, Factor, OneNumber, OwnCheck, Rules, RulesError, Strength, Sum, Take,
};

/// xx, yy, zz, yz, xz, xy.
pub type Stress = [f64; 6];
