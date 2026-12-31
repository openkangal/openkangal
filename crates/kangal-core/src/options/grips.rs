// SPDX-License-Identifier: AGPL-3.0-or-later
//! Settings of the arrows that pull a value in the view
//! (docs/design/grips.md).

use super::row::{Row, RowKind};
use super::table::PART;

/// What a dragged arrow catches on.
pub static CATCHES: Row = Row::new(
    "o_grip_catch",
    "grip_catch",
    &PART,
    "og_grips",
    RowKind::Choice {
        names: &["nothing", "faces", "all"],
        labels: &["opt_catch_nothing", "opt_catch_faces", "opt_catch_all"],
        default: 2,
    },
);

/// The step a dragged length goes in (mm); 0: a round one that follows the
/// zoom.
pub static STEP: Row = Row::new(
    "o_grip_step",
    "grip_step",
    &PART,
    "og_grips",
    RowKind::Length {
        default: 0.0,
        min: 0.0,
        max: 1000.0,
    },
);

/// The settings of this file.
pub static ROWS: &[Row] = &[CATCHES, STEP];
