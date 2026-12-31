// SPDX-License-Identifier: AGPL-3.0-or-later
//! Condensed parts: a part with very many unknowns brought down to the places
//! it is joined at and a few of its motions. Matrices go in and come out;
//! nothing here knows of meshes, documents or units.
//!
//! * [`Part`] is a stiffness, a mass and what is kept: numbers of the part,
//!   such as the ways and turns of a joint, as rows over its unknowns.
//! * [`condense`] brings it down, by the motions with the kept places held
//!   (R. R. Craig, M. Bampton) or with all of it free. The result is a hold:
//!   its frequencies are too high, never too low.
//! * [`join`] puts such parts together, also the same one many times, and
//!   [`swings`] gives the motions of what came out.
//! * [`Condensed::whole`] gives the part back in all its unknowns;
//!   [`rest_inside`] what the motions left out do there.
//! * [`by_parts`] finds very many motions of one large part by cutting it.
//! * [`Bending`] is what a mechanism needs of a part that bends while it
//!   moves.
//! * [`StateForm`] and [`matrix_text`] hand it to other programs; [`Stored`]
//!   is all of it as one text.
//!
//! Design: `docs/design/condensed-parts.md`.

mod bending;
mod by_parts;
mod condense;
mod error;
mod file;
mod free;
mod full;
mod held;
mod inside;
mod market;
mod part;
mod state;

pub use bending::{bending, BendRequest, Bending, Nodes, Place, PAIRS};
pub use by_parts::{by_parts, ByParts};
pub use condense::{condense, Condensed, Motions, Request, Way};
pub use error::CondenseError;
pub use file::Stored;
pub use full::{damping, join, swings, Full, Member};
pub use inside::{rest_inside, too_high};
pub use market::{matrix_text, read_matrix, read_pair, read_table, table_text};
pub use part::Part;
pub use state::StateForm;
