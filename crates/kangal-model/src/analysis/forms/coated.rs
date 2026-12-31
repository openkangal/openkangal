// SPDX-License-Identifier: AGPL-3.0-or-later
//! Coated Channel: a gas that reacts on the coated wall of round channels, as in a catalyst,
//! without a mesh (docs/design/coated-channels.md).

use super::cylinder::{by, switch};
use super::machine::line_chart;
use super::room::{choice, number};
use super::{always, Moves, Setting, Settings, StudyForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "coated";

fn by_speed(s: &Settings) -> bool {
    s.chosen("reacts") == "speed"
}

fn by_sticking(s: &Settings) -> bool {
    !by_speed(s)
}

fn has_coat(s: &Settings) -> bool {
    by_speed(s) && s.is_on("coat")
}

pub static COATED: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Coated Channel",
        family: Family::Flow,
        question: "map_ask_coated",
        command: "ana_case_coated",
        prompt: "prompt_ana_case_coated",
        basis: Basis::Numbers,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "taken")),
            SensorKind::Form(Watched::new(ID, "most")),
        ],
        first_sensors: 1,
        ..PLAIN
    },
    settings: &[
        number(
            "across",
            "f_ana_coat_across",
            Q::Length,
            [1.0, 1e-3, 1000.0],
        ),
        number("length", "f_ana_coat_length", Q::Length, [100.0, 1e-3, 1e6]),
        Setting {
            id: "channels",
            key: "f_ana_coat_channels",
            takes: Takes::Count {
                usual: 1,
                least: 1,
                most: 1_000_000,
            },
            when: always,
        },
        number(
            "speed",
            "f_ana_coat_speed",
            Q::Velocity,
            [5000.0, 1e-3, 1e6],
        ),
        number(
            "temperature",
            "f_ana_coat_temperature",
            Q::Temperature,
            [600.0, 250.0, 1500.0],
        ),
        number(
            "pressure",
            "f_ana_coat_pressure",
            Q::Pressure,
            [0.101_325, 1e-4, 10.0],
        ),
        choice(
            "gas",
            "f_ana_coat_gas",
            &[
                "monoxide", "methane", "propane", "hydrogen", "ammonia", "oxygen",
            ],
            &[
                "ana_air_gas_carbon_monoxide",
                "ana_fuel_methane",
                "ana_fuel_propane",
                "ana_fuel_hydrogen",
                "ana_air_gas_ammonia",
                "ana_air_gas_oxygen",
            ],
        ),
        choice(
            "reacts",
            "f_ana_coat_reacts",
            &["speed", "sticks"],
            &["ana_coat_by_speed", "ana_coat_by_sticking"],
        ),
        // 0 and refused until it is typed: it belongs to one coat.
        by(
            by_speed,
            number("wall", "f_ana_coat_wall", Q::Velocity, [0.0, 0.0, 1e9]),
        ),
        by(
            by_speed,
            number(
                "known_at",
                "f_ana_coat_known_at",
                Q::Temperature,
                [600.0, 250.0, 1500.0],
            ),
        ),
        // kJ/mol
        by(
            by_speed,
            number("barrier", "f_ana_coat_barrier", Q::Real, [0.0, 0.0, 500.0]),
        ),
        by(by_speed, switch("coat", "f_ana_coat_coat", false)),
        by(
            has_coat,
            number(
                "thickness",
                "f_ana_coat_thickness",
                Q::Length,
                [0.03, 1e-5, 10.0],
            ),
        ),
        // mm²/s; 0 and refused until it is typed.
        by(
            has_coat,
            number("inside", "f_ana_coat_inside", Q::Real, [0.0, 0.0, 1e4]),
        ),
        by(
            by_sticking,
            number("sticks", "f_ana_coat_sticks", Q::Real, [0.0, 0.0, 1.0]),
        ),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[],
    charts: &[
        line_chart(
            "along",
            "ana_coat_chart_along",
            ("ana_axis_coat_way", Q::Length),
            ("ana_axis_coat_left", Q::Real),
        ),
        line_chart(
            "warmth",
            "ana_coat_chart_warmth",
            ("ana_axis_coat_warmth", Q::Temperature),
            ("ana_coat_taken", Q::Real),
        ),
    ],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        // Percent.
        told("taken", "ana_coat_taken", "Gas Taken", Q::Real),
        told("by_hand", "ana_coat_by_hand", "The Same by Hand", Q::Real),
        told("most", "ana_coat_most", "Taken by a Perfect Coat", Q::Real),
        told("in_gas", "ana_coat_in_gas", "Held Back by the Gas", Q::Real),
        told(
            "works",
            "ana_coat_works",
            "Part of the Coat at Work",
            Q::Real,
        ),
        // mm/s
        told("wall", "ana_coat_wall", "Speed at the Wall", Q::Velocity),
        told(
            "nine_tenths",
            "ana_coat_nine_tenths",
            "Way That Takes Nine Tenths",
            Q::Length,
        ),
        // m³/s
        told("flow", "ana_coat_flow", "Gas through All", Q::Real),
    ],
    fields: &[],
    step: None,
};

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;

    #[test]
    fn a_coat_is_asked_for_beside_its_speed() {
        let usual = Filled::usual(&COATED);
        let is_asked = |f: &Filled<StudyForm>, id: &str| {
            let own = COATED.settings.iter().find(|s| s.id == id).unwrap();
            (own.when)(&f.settings)
        };
        assert!(is_asked(&usual, "wall") && !is_asked(&usual, "sticks"));
        assert!(!is_asked(&usual, "thickness"));
        let thick = usual.with("coat", 1.0).unwrap();
        assert!(is_asked(&thick, "inside"));
        let sticking = thick.with("reacts", 1.0).unwrap();
        assert!(is_asked(&sticking, "sticks") && !is_asked(&sticking, "inside"));
    }
}
