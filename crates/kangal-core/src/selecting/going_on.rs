// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a curve or a face may turn and still go on, for Tangent Chain
//! (docs/design/selection.md §1). Files from elsewhere are seldom exactly
//! smooth at their seams.
//!
//! Only picking follows it. A round or a chamfer finds the smooth edges it goes
//! along by its own, exact limit; the picks make the others part of it.

use crate::kernel::wireframe::TANGENT_ANGLE;
use crate::options::table::SELECTION;
use crate::options::{Options, Row, RowKind};

/// The largest turn a chain goes over, in degrees; 0: [`Turn::default`].
pub static CHAIN_TURN: Row = Row::new(
    "o_sel_chain_turn",
    "chain_turn",
    &SELECTION,
    "og_picking",
    RowKind::Angle {
        default: 0.0,
        min: 0.0,
        max: 45.0,
    },
);

/// The largest turns (radians) between what still goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub edges: f64,
    pub faces: f64,
    /// Of curves in a sketch.
    pub curves: f64,
}

impl Default for Turn {
    /// What a chain went over before there was a setting.
    fn default() -> Self {
        Turn {
            edges: 2.0 * TANGENT_ANGLE,
            faces: TANGENT_ANGLE,
            curves: 0.01,
        }
    }
}

impl Turn {
    /// One value for all, when the user gave one.
    pub fn of(options: &Options) -> Turn {
        let typed = options.number(&CHAIN_TURN).to_radians();
        if typed <= 0.0 {
            return Turn::default();
        }
        Turn {
            edges: typed,
            faces: typed,
            curves: typed,
        }
    }
}
