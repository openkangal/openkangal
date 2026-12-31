// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files of other programs read into a part: the readers are the crate
//! `kangal-exchange`; what a part keeps of a solid read is here.

pub mod stored;

pub use kangal_exchange::import::*;
pub use stored::{DatumShape, DatumSolid, StoredSolid};
