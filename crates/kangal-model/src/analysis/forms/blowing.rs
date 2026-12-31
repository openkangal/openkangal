// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blowing Wall: many small holes in a wall, or a porous one, through which fluid
//! enters a flow (docs/design/flow-case.md), or a row of single holes in the blades of a Blade
//! Passage (docs/design/blade-passage.md, "Rows of holes"). It belongs to the flows, which have code of
//! their own.

use super::{always, LoadForm, Setting, Settings, Symbol, Takes};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

/// rad
const DEGREE: f64 = std::f64::consts::PI / 180.0;
/// 20 °C.
const ROOM: f64 = 293.15;

const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity,
            usual,
            least,
            most,
        },
        when: always,
    }
}

fn has_holes(s: &Settings) -> bool {
    s.chosen("through") == "holes"
}

/// Asked for with holes only.
const fn of_holes(id: &'static str, key: &'static str, of: [f64; 3]) -> Setting {
    Setting {
        when: has_holes,
        ..number(id, key, Q::Real, of)
    }
}

pub static BLOWING: LoadForm = LoadForm {
    id: "blowing_wall",
    base: "Blowing Wall",
    command: "ana_blowing_wall",
    faces: FacesNeeded::Some,
    settings: &[
        Setting {
            id: "as",
            key: "f_ana_inlet_as",
            takes: Takes::Choice {
                ids: &["mass", "speed"],
                keys: &["ana_amount_mass", "ana_amount_speed"],
                usual: 0,
            },
            when: |s| !has_holes(s),
        },
        // kg/s, through all faces together.
        Setting {
            when: |s| match has_holes(s) {
                true => s.chosen("fed") == "mass",
                false => s.chosen("as") == "mass",
            },
            ..number("mass", "f_ana_inlet_mass", Q::Real, [0.001, 0.0, 1e6])
        },
        // m/s, over the whole wall and not in a hole.
        Setting {
            when: |s| !has_holes(s) && s.chosen("as") == "speed",
            ..number("speed", "f_ana_inlet_speed", Q::Real, [0.1, 0.0, 300.0])
        },
        number(
            "temperature",
            "f_ana_inlet_degrees",
            Q::Temperature,
            [ROOM, 1.0, 3000.0],
        ),
        Setting {
            when: |s| !has_holes(s),
            ..number("share", "f_ana_inlet_share", Q::Real, [0.0, 0.0, 1.0])
        },
        Setting {
            id: "through",
            key: "f_ana_blow_through",
            takes: Takes::Choice {
                ids: &["even", "holes"],
                keys: &["ana_blow_even", "ana_blow_holes"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "fed",
            key: "f_ana_blow_fed",
            takes: Takes::Choice {
                ids: &["mass", "pressure"],
                keys: &["ana_blow_fed_mass", "ana_blow_fed_pressure"],
                usual: 0,
            },
            when: has_holes,
        },
        // Total, absolute.
        Setting {
            when: |s| has_holes(s) && s.chosen("fed") == "pressure",
            ..number("from", "f_ana_blow_from", Q::Pressure, [0.11, 1e-4, 100.0])
        },
        // Of what a nozzle without losses lets through.
        Setting {
            when: |s| has_holes(s) && s.chosen("fed") == "pressure",
            ..number("part", "f_ana_blow_part", Q::Real, [0.75, 0.05, 1.0])
        },
        Setting {
            id: "count",
            key: "f_ana_blow_count",
            takes: Takes::Count {
                usual: 10,
                least: 1,
                most: 500,
            },
            when: has_holes,
        },
        Setting {
            when: has_holes,
            ..number(
                "diameter",
                "f_ana_blow_diameter",
                Q::Length,
                [0.5, 0.01, 100.0],
            )
        },
        Setting {
            when: has_holes,
            ..number(
                "angle",
                "f_ana_blow_angle",
                Q::Angle,
                [30.0 * DEGREE, 5.0 * DEGREE, 90.0 * DEGREE],
            )
        },
        Setting {
            when: has_holes,
            ..number(
                "turn",
                "f_ana_blow_turn",
                Q::Angle,
                [0.0, -180.0 * DEGREE, 180.0 * DEGREE],
            )
        },
        // Percent of the faces: along the axis the way the fluid goes, and outwards.
        of_holes("along_first", "f_ana_blow_along_first", [20.0, 0.0, 100.0]),
        of_holes("along_last", "f_ana_blow_along_last", [20.0, 0.0, 100.0]),
        of_holes(
            "height_first",
            "f_ana_blow_height_first",
            [10.0, 0.0, 100.0],
        ),
        of_holes("height_last", "f_ana_blow_height_last", [90.0, 0.0, 100.0]),
    ],
    idle_without: &[],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_flow",
};

/// Asked for since files were saved with the others.
pub(super) const LATER: &[&str] = &[
    "through",
    "fed",
    "from",
    "part",
    "count",
    "diameter",
    "angle",
    "turn",
    "along_first",
    "along_last",
    "height_first",
    "height_last",
];
