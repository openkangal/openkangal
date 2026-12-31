// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a flow is computed: what its rounds begin with, when they may end, how carefully they
//! are taken, and which equations tell of its turbulence.

use super::Eddies;
use kangal_field::RoomGrid;
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Runs {
    pub begins: Begins,
    pub until: Until,
    /// Shorter steps, and a simple scheme until little is out of balance: for flows that blow
    /// up.
    pub careful: bool,
    pub eddies: Eddies,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Begins {
    #[default]
    Rest,
    /// The flow in cells four times and twice as large, one after the other.
    Coarse,
    /// A flow computed before, as it is on the points of a grid.
    Known(Arc<RoomGrid>),
}

/// When the rounds of a steady flow may end before all balances.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Until {
    /// Forces and losses have hardly moved for long.
    #[default]
    Stands,
    /// Never.
    Settled,
    /// Forces, losses and what passes are known to this part of them.
    Known(f64),
}
