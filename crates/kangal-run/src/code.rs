// SPDX-License-Identifier: AGPL-3.0-or-later
//! The codes the program ends with. Scripts rely on them: a number never
//! gets another meaning.

/// Every study asked for has a solution that is up to date.
pub const DONE: u8 = 0;
/// A study was not computed, or failed; the others are told all the same.
pub const NOT_ALL: u8 = 1;
/// The arguments are wrong: nothing was opened or computed.
pub const ARGUMENTS: u8 = 2;
/// The file cannot be opened, or an input cannot be changed: nothing was
/// computed.
pub const INPUT: u8 = 3;
/// What was asked for was computed, but a file could not be written.
pub const NOT_WRITTEN: u8 = 4;
