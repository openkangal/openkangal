// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bladed Disc: a body that stands for a propeller, a fan or a rotor whose blades are not drawn
//! but told, radius by radius (docs/design/flow-case.md, "Bladed discs"). It belongs to the
//! flows, which have code of their own.

use super::stream_rows::{choice, count, number};
use super::{always, Line, LoadForm, RowsForm, Setting, Settings, Symbol, Takes};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

const ID: &str = "bladed_disc";

const fn switch(id: &'static str, key: &'static str, on: bool) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(on),
        when: always,
    }
}

/// A wheel of slender blades; any face of the body stands for it.
pub static BLADED_DISC: LoadForm = LoadForm {
    id: ID,
    base: "Bladed Disc",
    command: "ana_bladed_disc",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "toward",
            "f_ana_zone_toward",
            &["x", "y", "z", "neg_x", "neg_y", "neg_z"],
            &[
                "ana_toward_x",
                "ana_toward_y",
                "ana_toward_z",
                "ana_toward_neg_x",
                "ana_toward_neg_y",
                "ana_toward_neg_z",
            ],
            0,
        ),
        count("blades", "f_ana_disc_blades", [2, 1, 200]),
        number(
            "turns",
            "f_ana_disc_turns",
            Q::AngularVelocity,
            [3000.0, 1e-3, 1e6],
        ),
        choice(
            "hand",
            "f_ana_disc_hand",
            &["right", "left"],
            &["ana_disc_right", "ana_disc_left"],
            0,
        ),
        number("turned", "f_ana_disc_turned", Q::Angle, [0.0, -1.5, 1.5]),
        switch("held", "f_ana_disc_held", false),
        Setting {
            when: |s| s.is_on("held"),
            ..number("thrust", "f_ana_disc_thrust", Q::Force, [10.0, 1e-6, 1e9])
        },
        number("slope", "f_ana_disc_slope", Q::Real, [0.1, 1e-3, 0.2]),
        number("none", "f_ana_disc_none", Q::Angle, [0.0, -0.5, 0.5]),
        number("most", "f_ana_disc_most", Q::Real, [1.4, 0.01, 10.0]),
        number("drag", "f_ana_disc_drag", Q::Real, [0.01, 0.0, 2.0]),
        number("grows", "f_ana_disc_grows", Q::Real, [0.0, 0.0, 1.0]),
        switch("tip_loss", "f_ana_disc_tip_loss", true),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_flow",
};

/// Chord and angle by the radius.
fn blade(rows: &[Vec<f64>]) -> Vec<Line> {
    let line = |name: &str, k: usize| {
        let points = rows.iter().map(|r| [r[0], r[k]]).collect();
        (String::from(name), points)
    };
    vec![line("Chord, mm", 1), line("Angle, \u{b0}", 2)]
}

/// Radius and chord, mm, and the angle to the plane it turns in, degrees.
pub(super) static ROWS: &[RowsForm] = &[RowsForm {
    of: ID,
    key: "f_ana_disc_blade",
    columns: 3,
    when: |_: &Settings| true,
    holds: |r| r[0] > 0.0 && r[1] > 0.0 && r[2].abs() <= 90.0,
    rising: true,
    least: 2,
    axes: ["ana_axis_disc_radius", "ana_axis_disc_blade"],
    lines: blade,
}];
