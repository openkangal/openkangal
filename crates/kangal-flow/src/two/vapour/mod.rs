// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cavitation: a liquid that boils where its pressure falls below that of its vapour, and
//! falls together again where the pressure comes back. Liquid and vapour move as one, each cell
//! holding a share of both; the vapour grows as many small bubbles do (`rate`). The flow is
//! followed over time until it stands, and told as a mean.
//!
//! Design and sources: `docs/design/flow-two-fluids.md`.

mod case;
mod march;
mod rate;
mod result;
mod stirred;

pub use case::{Bubbles, Cavity, Passage, Rounds};
pub use march::solve_cavity;
pub use result::{CavityFlow, CavityPoint, Through};
