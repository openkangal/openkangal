// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each body of a Thin Part study is taken as: walls, a bar, or the solid
//! it is (docs/design/thin-part-case.md, "Walls, bars and solids in one
//! study").

use super::{always, ListForm, Setting, Settings, TableForm, Takes};
use crate::units::Quantity as Q;

fn is_wall(s: &Settings) -> bool {
    s.chosen("taken") == "wall"
}

pub(super) const BODIES: ListForm = ListForm {
    key: "f_ana_thin_bodies",
    settings: &[
        Setting {
            id: "taken",
            key: "f_ana_thin_taken",
            takes: Takes::Choice {
                ids: &["wall", "bar", "solid"],
                keys: &["ana_thin_as_wall", "ana_thin_as_bar", "ana_thin_as_solid"],
                usual: 0,
            },
            when: always,
        },
        // 0: as thick as the wall.
        Setting {
            id: "joint",
            key: "f_ana_thin_joint",
            takes: Takes::Number {
                quantity: Q::Length,
                usual: 0.0,
                least: 0.0,
                most: 1e4,
            },
            when: is_wall,
        },
    ],
};

/// What each body was taken as, where one is no wall.
pub(super) const TAKEN: TableForm = TableForm {
    id: "taken",
    name: "f_ana_thin_taken_as",
    columns: &[
        ("ana_col_thin_body", Q::Real),
        ("ana_col_thin_taken", Q::Real),
        ("ana_col_thin_elements", Q::Real),
    ],
    of_steps: false,
};

/// The bars with their sections and what they carry where the stress is
/// largest.
pub(super) const BARS: TableForm = TableForm {
    id: "bars",
    name: "f_ana_frame_bars",
    columns: &[
        ("ana_col_bar", Q::Real),
        ("ana_col_bar_length", Q::Length),
        ("ana_col_section_area", Q::Area),
        ("ana_col_bar_place", Q::Length),
        ("ana_col_bar_tension", Q::Force),
        ("ana_col_bar_moment", Q::Moment),
        ("ana_col_bar_torque", Q::Moment),
        ("ana_col_bar_stress", Q::Pressure),
    ],
    of_steps: false,
};
