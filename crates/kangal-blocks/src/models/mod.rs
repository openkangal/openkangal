// SPDX-License-Identifier: AGPL-3.0-or-later
//! Models written as equations, as blocks (docs/design/equation-models.md).

mod equations;
mod twin;

pub use equations::Equations;
pub use twin::{Beside, Spread};

use crate::BlockError;

fn drawn(e: impl std::fmt::Display) -> BlockError {
    BlockError::Drawn(e.to_string())
}
