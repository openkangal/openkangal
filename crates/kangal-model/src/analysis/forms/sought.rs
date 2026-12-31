// SPDX-License-Identifier: AGPL-3.0-or-later
//! What kinds share that can look for the stresses under their loads, for
//! frequencies or for the loads they buckle at: thin parts and frames.

use super::{always, Setting, TableForm, Takes};
use crate::analysis::gives::{told, Given};
use crate::analysis::kinds::StudyKind;
use crate::units::Quantity as Q;

pub(super) const SEEKS: Setting = Setting {
    id: "seeks",
    key: "f_ana_seeks",
    takes: Takes::Choice {
        ids: &["stresses", "frequencies", "buckling"],
        keys: &[
            "ana_seeks_stresses",
            "ana_seeks_frequencies",
            "ana_seeks_buckling",
        ],
        usual: 0,
    },
    when: always,
};

pub(super) const MODES: Setting = Setting {
    id: "modes",
    key: "f_ana_sought_modes",
    takes: Takes::Count {
        usual: StudyKind::MODES as u32,
        least: 1,
        most: StudyKind::MOST_MODES as u32,
    },
    when: |s| s.chosen("seeks") == "frequencies",
};

pub(super) const FACTORS: Setting = Setting {
    id: "factors",
    key: "f_ana_sought_factors",
    takes: Takes::Count {
        usual: StudyKind::FACTORS as u32,
        least: 1,
        most: StudyKind::MOST_FACTORS as u32,
    },
    when: |s| s.chosen("seeks") == "buckling",
};

pub(super) const DISPLACEMENT: Given = told(
    "max_displacement",
    "ana_max_displacement",
    "Largest Displacement",
    Q::Length,
);
pub(super) const VON_MISES: Given = told(
    "max_von_mises",
    "ana_max_von_mises",
    "Largest von Mises",
    Q::Pressure,
);
pub(super) const FREQUENCY: Given = told(
    "lowest_frequency",
    "ana_sought_frequency",
    "Lowest Frequency",
    Q::Frequency,
);
pub(super) const FACTOR: Given = told(
    "load_factor",
    "ana_sought_factor",
    "First Load Factor",
    Q::Real,
);

/// The shares of the mass that go along, in percent.
pub(super) const MODE_TABLE: TableForm = TableForm {
    id: "modes",
    name: "f_ana_sought_mode_table",
    columns: &[
        ("ana_col_sought_frequency", Q::Frequency),
        ("ana_col_mass_x", Q::Real),
        ("ana_col_mass_y", Q::Real),
        ("ana_col_mass_z", Q::Real),
    ],
    of_steps: true,
};

pub(super) const FACTOR_TABLE: TableForm = TableForm {
    id: "factors",
    name: "f_ana_sought_factor_table",
    columns: &[("ana_col_sought_factor", Q::Real)],
    of_steps: true,
};

pub(super) const REACTIONS: TableForm = TableForm {
    id: "reactions",
    name: "f_ana_sought_reactions",
    columns: &[
        ("ana_col_restraint", Q::Real),
        ("ana_col_force_x", Q::Force),
        ("ana_col_force_y", Q::Force),
        ("ana_col_force_z", Q::Force),
        ("ana_col_moment_x", Q::Moment),
        ("ana_col_moment_y", Q::Moment),
        ("ana_col_moment_z", Q::Moment),
    ],
    of_steps: false,
};
