// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows that say what something turns about: the axis of its faces, or a
//! direction through a point.

use super::{always, Setting, Settings, Takes};
use crate::units::Quantity;

fn has_point(s: &Settings) -> bool {
    s.chosen("axis") != "faces"
}

const fn place(id: &'static str, key: &'static str) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity: Quantity::Length,
            usual: 0.0,
            least: -1e6,
            most: 1e6,
        },
        when: has_point,
    }
}

pub(super) const AXIS: Setting = Setting {
    id: "axis",
    key: "f_ana_turn_axis",
    takes: Takes::Choice {
        ids: &["faces", "x", "y", "z"],
        keys: &[
            "ana_turn_axis_faces",
            "ana_toward_x",
            "ana_toward_y",
            "ana_toward_z",
        ],
        usual: 0,
    },
    when: always,
};
pub(super) const AT_X: Setting = place("at_x", "f_ana_turn_at_x");
pub(super) const AT_Y: Setting = place("at_y", "f_ana_turn_at_y");
pub(super) const AT_Z: Setting = place("at_z", "f_ana_turn_at_z");
