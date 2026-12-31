// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moved Part: a stiff part that moves through a flow over time as told, such as a valve that
//! closes, a piston, a flap, a wheel; or as the flow pushes it, against its weight and a spring
//! (docs/design/flow-structure.md). It belongs to the flows,
//! which have code of their own.

use super::stream_rows::{choice, count, number};
use super::turning_axis::{AT_X, AT_Y, AT_Z, AXIS};
use super::{always, Line, LoadForm, RowsForm, Setting, Settings, Symbol, Takes};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

const ID: &str = "moved_part";

fn turns(s: &Settings) -> bool {
    s.chosen("how") == "turns"
}

fn shifts(s: &Settings) -> bool {
    s.chosen("how") == "shifts"
}

fn along_one(s: &Settings) -> bool {
    turns(s) || shifts(s)
}

fn is_told(s: &Settings) -> bool {
    s.chosen("course") == "table"
}

fn swings(s: &Settings) -> bool {
    s.chosen("course") == "swings"
}

fn is_steady(s: &Settings) -> bool {
    s.chosen("course") == "steady"
}

fn is_pushed(s: &Settings) -> bool {
    s.chosen("course") == "flow"
}

fn springs(s: &Settings) -> bool {
    is_pushed(s) && along_one(s)
}

fn stops(s: &Settings) -> bool {
    springs(s) && s.is_on("stops")
}

const fn switch(id: &'static str, key: &'static str, on: bool) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(on),
        when: always,
    }
}

/// A part that moves; any of its faces stands for it.
pub static MOVED_PART: LoadForm = LoadForm {
    id: ID,
    base: "Moved Part",
    command: "ana_moved_part",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "how",
            "f_ana_moved_how",
            &["shifts", "turns", "free"],
            &["ana_moved_shifts", "ana_moved_turns", "ana_moved_free"],
            0,
        ),
        Setting {
            when: shifts,
            ..choice(
                "along",
                "f_ana_moved_along",
                &["x", "y", "z"],
                &["ana_toward_x", "ana_toward_y", "ana_toward_z"],
                0,
            )
        },
        Setting {
            when: turns,
            ..AXIS
        },
        Setting {
            when: |s| turns(s) && s.chosen("axis") != "faces",
            ..AT_X
        },
        Setting {
            when: |s| turns(s) && s.chosen("axis") != "faces",
            ..AT_Y
        },
        Setting {
            when: |s| turns(s) && s.chosen("axis") != "faces",
            ..AT_Z
        },
        choice(
            "course",
            "f_ana_moved_course",
            &["table", "swings", "steady", "flow"],
            &[
                "ana_moved_table",
                "ana_moved_swings",
                "ana_moved_steady",
                "ana_moved_flow",
            ],
            0,
        ),
        Setting {
            when: |s| swings(s) && shifts(s),
            ..number("way", "f_ana_moved_way", Q::Length, [5.0, 0.0, 1e4])
        },
        Setting {
            when: |s| swings(s) && turns(s),
            ..number("angle", "f_ana_moved_angle", Q::Angle, [0.2, 0.0, 6.3])
        },
        Setting {
            when: swings,
            ..number(
                "frequency",
                "f_ana_moved_frequency",
                Q::Frequency,
                [1.0, 0.0, 1e5],
            )
        },
        Setting {
            when: |s| is_steady(s) && shifts(s),
            ..number("speed", "f_ana_moved_speed", Q::Velocity, [10.0, -1e6, 1e6])
        },
        Setting {
            when: |s| is_steady(s) && turns(s),
            ..number(
                "rate",
                "f_ana_moved_rate",
                Q::AngularVelocity,
                [100.0, -1e6, 1e6],
            )
        },
        Setting {
            when: |s| is_steady(s) && turns(s),
            ..count("blades", "f_ana_moved_blades", [1, 1, 1000])
        },
        Setting {
            when: is_pushed,
            ..choice(
                "weighed",
                "f_ana_moved_weighed",
                &["material", "typed"],
                &["ana_moved_by_material", "ana_moved_mass_typed"],
                0,
            )
        },
        Setting {
            when: |s| is_pushed(s) && s.chosen("weighed") == "typed",
            ..number("mass", "f_ana_moved_mass", Q::Mass, [0.1, 1e-9, 1e9])
        },
        Setting {
            when: is_pushed,
            ..choice(
                "down",
                "f_ana_moved_down",
                &["none", "x", "y", "z", "neg_x", "neg_y", "neg_z"],
                &[
                    "ana_moved_no_weight",
                    "ana_toward_x",
                    "ana_toward_y",
                    "ana_toward_z",
                    "ana_toward_neg_x",
                    "ana_toward_neg_y",
                    "ana_toward_neg_z",
                ],
                6,
            )
        },
        Setting {
            when: |s| springs(s) && shifts(s),
            ..number("spring", "f_ana_moved_spring", Q::Real, [0.0, 0.0, 1e9])
        },
        Setting {
            when: |s| springs(s) && turns(s),
            ..number(
                "spring_turn",
                "f_ana_moved_spring_turn",
                Q::Real,
                [0.0, 0.0, 1e9],
            )
        },
        Setting {
            when: |s| springs(s) && shifts(s) && s.get("spring") > 0.0,
            ..number("loose", "f_ana_moved_loose", Q::Length, [0.0, -1e5, 1e5])
        },
        Setting {
            when: |s| springs(s) && turns(s) && s.get("spring_turn") > 0.0,
            ..number(
                "loose_turn",
                "f_ana_moved_loose_turn",
                Q::Angle,
                [0.0, -100.0, 100.0],
            )
        },
        Setting {
            when: |s| springs(s) && shifts(s),
            ..number("damping", "f_ana_moved_damping", Q::Real, [0.0, 0.0, 1e9])
        },
        Setting {
            when: |s| springs(s) && turns(s),
            ..number(
                "damping_turn",
                "f_ana_moved_damping_turn",
                Q::Real,
                [0.0, 0.0, 1e9],
            )
        },
        Setting {
            when: springs,
            ..switch("stops", "f_ana_moved_stops", false)
        },
        Setting {
            when: |s| stops(s) && shifts(s),
            ..number("low", "f_ana_moved_low", Q::Length, [0.0, -1e5, 0.0])
        },
        Setting {
            when: |s| stops(s) && shifts(s),
            ..number("high", "f_ana_moved_high", Q::Length, [10.0, 0.0, 1e5])
        },
        Setting {
            when: |s| stops(s) && turns(s),
            ..number(
                "low_turn",
                "f_ana_moved_low_turn",
                Q::Angle,
                [0.0, -100.0, 0.0],
            )
        },
        Setting {
            when: |s| stops(s) && turns(s),
            ..number(
                "high_turn",
                "f_ana_moved_high_turn",
                Q::Angle,
                [1.0, 0.0, 100.0],
            )
        },
        Setting {
            when: stops,
            ..number("bounce", "f_ana_moved_bounce", Q::Real, [0.0, 0.0, 1.0])
        },
        switch("shuts", "f_ana_moved_shuts", false),
        Setting {
            when: |s| s.is_on("shuts"),
            ..number("gap", "f_ana_moved_gap", Q::Length, [0.5, 1e-3, 1e3])
        },
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_flow",
};

/// Asked for since files were saved with the others.
pub(super) const LATER: &[&str] = &[
    "speed",
    "rate",
    "blades",
    "weighed",
    "mass",
    "down",
    "spring",
    "spring_turn",
    "loose",
    "loose_turn",
    "damping",
    "damping_turn",
    "stops",
    "low",
    "high",
    "low_turn",
    "high_turn",
    "bounce",
    "shuts",
    "gap",
];

fn courses(rows: &[Vec<f64>]) -> Vec<Line> {
    vec![(String::new(), rows.iter().map(|r| [r[0], r[1]]).collect())]
}

const fn rows(key: &'static str, axis: &'static str, when: fn(&Settings) -> bool) -> RowsForm {
    RowsForm {
        of: ID,
        key,
        columns: 2,
        when,
        holds: |r| r[0] >= 0.0,
        rising: true,
        least: 1,
        axes: ["ana_axis_time", axis],
        lines: courses,
    }
}

/// s, and mm or degrees from where it is drawn.
pub(super) static ROWS: &[RowsForm] = &[
    rows("f_ana_moved_ways", "ana_axis_moved_way", |s| {
        is_told(s) && shifts(s)
    }),
    rows("f_ana_moved_angles", "ana_axis_moved_angle", |s| {
        is_told(s) && turns(s)
    }),
];
