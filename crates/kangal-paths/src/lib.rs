// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool paths for a cutter that stands upright (docs/design/tool-paths.md):
//! the part is clamped once, Z points out of it, lengths in mm.
//!
//! - [`piece`]: lines and arcs, and rings of them; [`offset`] moves rings.
//! - [`holes`]: how deep a drill goes, and in which order.
//! - [`mill`]: the ways round an outline and in a pocket.
//! - [`entry`]: down into the metal on a ramp or a helix.
//! - [`facing`]: a top cut flat.
//! - [`field`]: the raw piece as heights, cut move by move.
//! - [`follow`]: a program read back, with tool, holder, table and clamps.
//! - [`form`]: over free forms, by layers, lines and heights.
//! - [`inside_first`]: which outline comes before which.
//! - [`lathe`]: turning.
//! - [`leads`]: in and out beside an outline, bridges that hold the piece.
//! - [`moves`]: the path, one list of moves; everything reads it.
//! - [`rest`]: the corners a larger cutter left.
//! - [`sides`]: a table that turns and tilts the part.
//! - [`steps`]: a raw piece handed on from one tool to the next.
//! - [`time`]: how long it takes.
//! - [`touch`]: words that let the machine find a hole, an edge, a corner.
//! - [`words`] writes it for a machine, [`reader`] reads it back.
//! - [`cutting`]: speeds, forces, tool life.
//! - [`clear`]: does the tool go into the part?
//!
//! The ways of a pocket keep an even distance from each other. How deep the
//! cutter is in the metal at a corner is not looked at, on purpose
//! (docs/design/tool-paths.md, "What is not built").

pub mod clear;
pub mod cutting;
pub mod entry;
pub mod facing;
pub mod field;
pub mod follow;
pub mod form;
mod grid;
pub mod holes;
pub mod inside_first;
pub mod lathe;
pub mod leads;
pub mod mill;
pub mod moves;
pub mod offset;
pub mod piece;
pub mod reader;
pub mod rest;
pub mod sides;
pub mod steps;
pub mod time;
pub mod touch;
pub mod words;
