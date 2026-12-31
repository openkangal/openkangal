// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cured Corner study: by how much the corner of a laminate closes, and the angle of
//! the tool that makes up for it.

use super::{asked, warmth};
use crate::analysis::forms::room::{choice, number};
use crate::analysis::forms::{Moves, Settings, StudyForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "cured_corner";

fn by_resin(s: &Settings) -> bool {
    s.chosen("shrinks") == "resin"
}

fn by_ply(s: &Settings) -> bool {
    s.chosen("shrinks") == "ply"
}

pub static CURED_CORNER: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Cured Corner",
        family: Family::Structure,
        question: "map_ask_cured_corner",
        command: "ana_case_cured_corner",
        prompt: "prompt_ana_case_cured_corner",
        basis: Basis::Numbers,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "closes")),
            SensorKind::Form(Watched::new(ID, "tool")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        // Degrees between the walls.
        number("inside", "f_ana_corner_inside", Q::Real, [90.0, 0.0, 179.9]),
        // Millionths a K.
        number(
            "along",
            "f_ana_corner_along",
            Q::Real,
            [3.0, -100.0, 1000.0],
        ),
        number(
            "through",
            "f_ana_corner_through",
            Q::Real,
            [35.0, -100.0, 1000.0],
        ),
        warmth("sets_at", "f_ana_corner_sets_at", 453.15),
        warmth("used_at", "f_ana_corner_used_at", 293.15),
        choice(
            "shrinks",
            "f_ana_corner_shrinks",
            &["not", "resin", "ply"],
            &[
                "ana_corner_shrinks_not",
                "ana_corner_shrinks_resin",
                "ana_corner_shrinks_ply",
            ],
        ),
        // Percent.
        asked(
            number("lost", "f_ana_corner_lost", Q::Real, [0.0, 0.0, 20.0]),
            by_resin,
        ),
        asked(
            number("fibres", "f_ana_corner_fibres", Q::Real, [60.0, 0.0, 95.0]),
            by_resin,
        ),
        asked(
            number(
                "fibre_young",
                "f_ana_corner_fibre_young",
                Q::Pressure,
                [230_000.0, 1.0, 2e6],
            ),
            by_resin,
        ),
        asked(
            number(
                "resin_young",
                "f_ana_corner_resin_young",
                Q::Pressure,
                [3000.0, 1.0, 1e6],
            ),
            by_resin,
        ),
        asked(
            number(
                "lost_along",
                "f_ana_corner_lost_along",
                Q::Real,
                [0.0, 0.0, 10.0],
            ),
            by_ply,
        ),
        asked(
            number(
                "lost_through",
                "f_ana_corner_lost_through",
                Q::Real,
                [0.0, 0.0, 10.0],
            ),
            by_ply,
        ),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[],
    charts: &[],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("closes", "ana_corner_closes", "Closes by Degrees", Q::Real),
        told(
            "becomes",
            "ana_corner_becomes",
            "Inside Angle It Gets in Degrees",
            Q::Real,
        ),
        told(
            "tool",
            "ana_corner_tool",
            "Inside Angle of the Tool in Degrees",
            Q::Real,
        ),
        told(
            "by_heat",
            "ana_corner_by_heat",
            "Of That by Cooling",
            Q::Real,
        ),
    ],
    fields: &[],
    step: None,
};
