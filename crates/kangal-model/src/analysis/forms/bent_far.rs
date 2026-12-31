// SPDX-License-Identifier: AGPL-3.0-or-later
//! What thin parts and frames share that are followed as they bend far
//! (docs/design/shells-and-beams.md, "Bent far").

use super::{always, ChartForm, Setting, Settings, TableForm, Takes};
use crate::analysis::gives::{told, Given};
use crate::units::Quantity as Q;

fn seeks_stresses(s: &Settings) -> bool {
    s.chosen("seeks") == "stresses"
}

/// Does a study follow its bodies as they bend far? No for every kind that is
/// not asked it.
pub fn bends_far(s: &Settings) -> bool {
    s.asked().any(|(own, v)| own.key == FAR.key && v != 0.0)
}

/// The same for the kinds that are, for [`Setting::when`].
pub(super) fn is_far(s: &Settings) -> bool {
    seeks_stresses(s) && s.is_on(FAR.id)
}

pub(super) const FAR: Setting = Setting {
    id: "far",
    key: "f_ana_far",
    takes: Takes::Switch(false),
    when: seeks_stresses,
};

/// As a part of the loads.
pub(super) const LARGEST: Setting = Setting {
    id: "far_step",
    key: "f_ana_far_step",
    takes: Takes::Number {
        quantity: Q::Real,
        usual: 0.2,
        least: 0.001,
        most: 1.0,
    },
    when: is_far,
};

/// The states kept, one after the other.
pub(super) const STEPS: TableForm = TableForm {
    id: "far_steps",
    name: "f_ana_far_steps",
    columns: &[
        ("ana_col_far_part", Q::Real),
        ("ana_col_far_way", Q::Length),
        ("ana_col_far_stress", Q::Pressure),
        ("ana_col_far_plastic", Q::Real),
    ],
    of_steps: true,
};

pub(super) const PATH: ChartForm = ChartForm {
    id: "far_path",
    name: "f_ana_far_path",
    x: ("ana_col_far_way", Q::Length),
    y: ("ana_col_far_part", Q::Real),
    logarithmic: [false; 2],
};

/// The part of the loads that was reached, and that at which it gave way.
pub(super) const REACHED: Given = told("reached", "ana_far_reached", "Loads Reached", Q::Real);
pub(super) const GIVES_WAY: Given = told("gives_way", "ana_far_peak", "Gives Way At", Q::Real);

fn is_rope(s: &Settings) -> bool {
    s.chosen("pulls") == "rope"
}

/// What a bar of a frame is.
pub(super) const AS: Setting = Setting {
    id: "pulls",
    key: "f_ana_frame_as",
    takes: Takes::Choice {
        ids: &["bar", "rope"],
        keys: &["ana_frame_as_bar", "ana_frame_as_rope"],
        usual: 0,
    },
    when: always,
};

/// Percent of its length; below 0 it pulls before there is a load.
pub(super) const LONGER: Setting = Setting {
    id: "longer",
    key: "f_ana_rope_longer",
    takes: Takes::Number {
        quantity: Q::Real,
        usual: 0.0,
        least: -10.0,
        most: 100.0,
    },
    when: is_rope,
};

pub(super) const ROPES: TableForm = TableForm {
    id: "ropes",
    name: "f_ana_frame_ropes",
    columns: &[
        ("ana_col_bar", Q::Real),
        ("ana_col_rope_length", Q::Length),
        ("ana_col_rope_first", Q::Force),
        ("ana_col_rope_last", Q::Force),
        ("ana_col_rope_sag", Q::Length),
    ],
    of_steps: false,
};
