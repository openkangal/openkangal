// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows that turn and move the cells of a TPMS or Lattice Fill
//! (docs/design/general-options.md, "Generative Texture"), under More.

use crate::command::{Field, FieldValue};
use crate::implicit::{ImplicitBody, PLACEMENT};

/// The rows, in the order of [`PLACEMENT`]: three angles, three lengths.
pub const KEYS: [&str; 6] = [
    "f_gt_turn_x",
    "f_gt_turn_y",
    "f_gt_turn_z",
    "f_gt_shift_x",
    "f_gt_shift_y",
    "f_gt_shift_z",
];

/// The parameter row `key` edits.
pub(super) fn name(key: &str) -> Option<&'static str> {
    KEYS.iter().position(|k| *k == key).map(|i| PLACEMENT[i])
}

/// Do the cells stand otherwise than as the part's axes?
pub(super) fn placed(data: &ImplicitBody) -> bool {
    PLACEMENT
        .iter()
        .any(|name| data.param(name).unwrap_or(0.0) != 0.0)
}

pub(super) fn rows(data: &ImplicitBody) -> Vec<Field> {
    KEYS.iter()
        .zip(PLACEMENT)
        .enumerate()
        .map(|(i, (key, name))| {
            let v = data.param(name).unwrap_or(0.0);
            Field {
                key,
                value: if i < 3 {
                    FieldValue::Angle(v)
                } else {
                    FieldValue::Length(v)
                },
            }
        })
        .collect()
}
