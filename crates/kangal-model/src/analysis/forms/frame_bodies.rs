// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Frame study asks for each bar: whether it counts with the section it is drawn
//! with, or with one given by its sizes (docs/design/frame-case.md, "Sections by
//! their sizes"), and whether it is a rope.

use super::bent_far;
use super::stream_rows::{choice, number};
use super::{ListForm, Setting, Settings};
use crate::units::Quantity as Q;

fn is_given(s: &Settings) -> bool {
    s.chosen("section") != "drawn"
}

fn is_round(s: &Settings) -> bool {
    matches!(s.chosen("section"), "tube" | "rod")
}

fn has_wall(s: &Settings) -> bool {
    is_given(s) && !matches!(s.chosen("section"), "flat" | "rod")
}

fn has_flange(s: &Settings) -> bool {
    matches!(s.chosen("section"), "i" | "u" | "t")
}

/// All a bar can be asked for.
pub static BAR_ASKS: &[&str] = &[
    "section", "height", "width", "diameter", "wall", "flange", "turned", "aside", "above",
    "pulls", "longer",
];

pub(super) const BODIES: ListForm = ListForm {
    key: "f_ana_bar_bodies",
    settings: &[
        choice(
            "section",
            "f_ana_bar_section",
            &["drawn", "i", "u", "t", "l", "box", "tube", "flat", "rod"],
            &[
                "ana_bar_drawn",
                "ana_bar_i",
                "ana_bar_u",
                "ana_bar_t",
                "ana_bar_l",
                "ana_bar_box",
                "ana_bar_tube",
                "ana_bar_flat",
                "ana_bar_rod",
            ],
            0,
        ),
        Setting {
            when: |s| is_given(s) && !is_round(s),
            ..number("height", "f_ana_bar_height", Q::Length, [40.0, 1e-3, 1e5])
        },
        Setting {
            when: |s| is_given(s) && !is_round(s),
            ..number("width", "f_ana_bar_width", Q::Length, [40.0, 1e-3, 1e5])
        },
        Setting {
            when: is_round,
            ..number(
                "diameter",
                "f_ana_bar_diameter",
                Q::Length,
                [40.0, 1e-3, 1e5],
            )
        },
        Setting {
            when: has_wall,
            ..number("wall", "f_ana_bar_wall", Q::Length, [3.0, 1e-3, 1e4])
        },
        Setting {
            when: has_flange,
            ..number("flange", "f_ana_bar_flange", Q::Length, [3.0, 1e-3, 1e4])
        },
        Setting {
            when: is_given,
            ..number("turned", "f_ana_bar_turned", Q::Angle, [0.0, -6.3, 6.3])
        },
        Setting {
            when: is_given,
            ..number("aside", "f_ana_bar_aside", Q::Length, [0.0, -1e5, 1e5])
        },
        Setting {
            when: is_given,
            ..number("above", "f_ana_bar_above", Q::Length, [0.0, -1e5, 1e5])
        },
        bent_far::AS,
        bent_far::LONGER,
    ],
};
