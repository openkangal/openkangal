// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files for other programs: the writers are the crate `kangal-exchange`; what
//! they need of a part's bodies is gathered here.

mod part_body;

pub use kangal_exchange::export::*;
pub use part_body::{appearance, skipped_note, step_body, STEP_FIT};
