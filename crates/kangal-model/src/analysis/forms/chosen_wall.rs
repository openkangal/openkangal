// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chosen Wall: what the user says of a wall of a Thin Part study instead of
//! leaving it to be found (docs/design/thin-part-case.md, "Walls by choice").
//! It stands among the loads, for it is picked on faces like one.

use super::stream_rows::{choice, number};
use super::{FacesNeeded, Line, LoadForm, RowsForm, Setting, Settings, Symbol};
use crate::units::Quantity as Q;

const ID: &str = "chosen_wall";

fn is_table(s: &Settings) -> bool {
    s.chosen("thickness") == "table"
}

/// Of one read at every place the picked side stays where it is.
fn may_lie_elsewhere(s: &Settings) -> bool {
    s.chosen("thickness") != "everywhere"
}

pub static CHOSEN_WALL: LoadForm = LoadForm {
    id: ID,
    base: "Chosen Wall",
    command: "ana_chosen_wall",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "thickness",
            "f_ana_wall_thickness",
            &["found", "everywhere", "typed", "table"],
            &[
                "ana_wall_found",
                "ana_wall_everywhere",
                "ana_wall_typed",
                "ana_wall_table",
            ],
            0,
        ),
        Setting {
            when: |s| s.chosen("thickness") == "typed",
            ..number("thick", "f_ana_wall_thick", Q::Length, [1.0, 1e-3, 1e3])
        },
        Setting {
            when: is_table,
            ..choice(
                "along",
                "f_ana_wall_along",
                &["x", "y", "z"],
                &["ana_toward_x", "ana_toward_y", "ana_toward_z"],
                0,
            )
        },
        Setting {
            when: may_lie_elsewhere,
            ..choice(
                "lies",
                "f_ana_wall_lies",
                &["middle", "under", "off"],
                &["ana_wall_middle", "ana_wall_under", "ana_wall_off"],
                0,
            )
        },
        Setting {
            when: |s| may_lie_elsewhere(s) && s.chosen("lies") == "off",
            ..number("off", "f_ana_wall_by", Q::Length, [0.0, -1e3, 1e3])
        },
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_thin_case",
};

fn by_place(rows: &[Vec<f64>]) -> Vec<Line> {
    vec![(String::new(), rows.iter().map(|r| [r[0], r[1]]).collect())]
}

/// The place along the axis and the thickness there, both mm.
pub(super) static ROWS: &[RowsForm] = &[RowsForm {
    of: ID,
    key: "f_ana_wall_rows",
    columns: 2,
    when: is_table,
    holds: |r| r[1] > 0.0,
    rising: true,
    least: 1,
    axes: ["ana_axis_wall_place", "ana_axis_wall_thick"],
    lines: by_place,
}];
