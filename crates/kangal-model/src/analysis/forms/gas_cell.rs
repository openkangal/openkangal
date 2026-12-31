// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fuel Cell: voltage, power, heat and gases of a cell with a membrane, or of an electrolyser,
//! which runs the other way (docs/design/gas-cells.md).

use super::cylinder::{by, switch};
use super::machine::line_chart;
use super::room::{choice, number};
use super::{always, Moves, Setting, Settings, StudyForm, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "gas_cell";

fn gives_current(s: &Settings) -> bool {
    s.chosen("works") == "cell"
}

fn makes_gas(s: &Settings) -> bool {
    !gives_current(s)
}

fn is_limited(s: &Settings) -> bool {
    gives_current(s) && s.is_on("limited")
}

/// A for each cm² of the cell.
const DENSITY: (&str, Q) = ("ana_axis_gcell_current", Q::Real);

pub static GAS_CELL: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Fuel Cell",
        family: Family::Electric,
        question: "map_ask_gas_cell",
        command: "ana_case_gas_cell",
        prompt: "prompt_ana_case_gas_cell",
        basis: Basis::Numbers,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "each")),
            SensorKind::Form(Watched::new(ID, "power")),
            SensorKind::Form(Watched::new(ID, "heat")),
            SensorKind::Form(Watched::new(ID, "efficiency")),
            SensorKind::Form(Watched::new(ID, "hydrogen")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        choice(
            "works",
            "f_ana_gcell_works",
            &["cell", "electrolyser"],
            &["ana_gcell_cell", "ana_gcell_electrolyser"],
        ),
        Setting {
            id: "cells",
            key: "f_ana_gcell_cells",
            takes: Takes::Count {
                usual: 50,
                least: 1,
                most: 10_000,
            },
            when: always,
        },
        number("area", "f_ana_gcell_area", Q::Area, [10_000.0, 1.0, 1e8]),
        number(
            "current",
            "f_ana_gcell_current",
            Q::Current,
            [100.0, 1e-6, 1e6],
        ),
        number(
            "temperature",
            "f_ana_gcell_temperature",
            Q::Temperature,
            [353.15, 323.15, 373.15],
        ),
        number(
            "hydrogen_side",
            "f_ana_gcell_hydrogen_side",
            Q::Pressure,
            [0.15, 0.01, 10.0],
        ),
        number(
            "oxygen_side",
            "f_ana_gcell_oxygen_side",
            Q::Pressure,
            [0.15, 0.01, 10.0],
        ),
        by(
            gives_current,
            number("oxygen", "f_ana_gcell_oxygen", Q::Real, [21.0, 1.0, 100.0]),
        ),
        by(
            gives_current,
            number("moist", "f_ana_gcell_moist", Q::Real, [100.0, 0.0, 100.0]),
        ),
        by(
            gives_current,
            number(
                "platinum",
                "f_ana_gcell_platinum",
                Q::Real,
                [150.0, 0.1, 1e5],
            ),
        ),
        // A/cm²; 0 and refused until it is typed: no number was confirmed.
        by(
            makes_gas,
            number("rest", "f_ana_gcell_rest", Q::Real, [0.0, 0.0, 10.0]),
        ),
        by(
            makes_gas,
            number("helps", "f_ana_gcell_helps", Q::Real, [0.5, 0.01, 2.0]),
        ),
        number(
            "membrane",
            "f_ana_gcell_membrane",
            Q::Length,
            [0.025, 1e-3, 2.0],
        ),
        // Ohm cm².
        number("contact", "f_ana_gcell_contact", Q::Real, [0.0, 0.0, 100.0]),
        by(
            gives_current,
            switch("limited", "f_ana_gcell_limited", false),
        ),
        by(
            is_limited,
            number("most", "f_ana_gcell_most", Q::Real, [2.0, 1e-3, 100.0]),
        ),
        by(gives_current, switch("along", "f_ana_gcell_along", false)),
        by(
            gives_current,
            number(
                "much_hydrogen",
                "f_ana_gcell_much_hydrogen",
                Q::Real,
                [1.5, 1.0, 100.0],
            ),
        ),
        by(
            gives_current,
            number(
                "much_air",
                "f_ana_gcell_much_air",
                Q::Real,
                [2.0, 1.0, 100.0],
            ),
        ),
        by(
            makes_gas,
            number("makes", "f_ana_gcell_makes", Q::Real, [100.0, 1.0, 100.0]),
        ),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "parts",
            name: "ana_gcell_table_parts",
            columns: &[
                ("ana_gcell_col_part", Q::Real),
                ("ana_gcell_col_voltage", Q::Voltage),
            ],
            of_steps: false,
        },
        TableForm {
            id: "gases",
            name: "ana_gcell_table_gases",
            columns: &[
                ("ana_col_gas", Q::Real),
                ("ana_gcell_col_mass", Q::Real),
                ("ana_gcell_col_litres", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        line_chart(
            "curve",
            "ana_gcell_chart_curve",
            DENSITY,
            ("ana_gcell_each", Q::Voltage),
        ),
        line_chart(
            "power",
            "ana_gcell_chart_power",
            DENSITY,
            ("ana_axis_gcell_power", Q::Real),
        ),
        line_chart(
            "along",
            "ana_gcell_chart_along",
            ("ana_axis_gcell_way", Q::Real),
            DENSITY,
        ),
    ],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("each", "ana_gcell_each", "Voltage of a Cell", Q::Voltage),
        told("all", "ana_gcell_all", "Voltage of All", Q::Voltage),
        told(
            "without_loss",
            "ana_gcell_without_loss",
            "Voltage without Loss",
            Q::Voltage,
        ),
        // A/cm²
        told("density", "ana_gcell_density", "Current by Area", Q::Real),
        told("power", "ana_gcell_power", "Electric Power", Q::Power),
        told("heat", "ana_gcell_heat", "Heat to Take Away", Q::Power),
        // Percent.
        told(
            "efficiency",
            "ana_gcell_efficiency",
            "Of the Upper Heat",
            Q::Real,
        ),
        // g/h
        told("hydrogen", "ana_gcell_hydrogen", "Hydrogen", Q::Real),
        told("water", "ana_gcell_water", "Water", Q::Real),
        // kWh/kg
        told(
            "work",
            "ana_gcell_work",
            "Work for a Kilogram of Hydrogen",
            Q::Real,
        ),
        told(
            "uneven",
            "ana_gcell_uneven",
            "Largest over Mean Current",
            Q::Real,
        ),
    ],
    fields: &[],
    step: None,
};

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;

    #[test]
    fn each_way_asks_for_its_own() {
        let usual = Filled::usual(&GAS_CELL);
        let is_asked = |f: &Filled<StudyForm>, id: &str| {
            let own = GAS_CELL.settings.iter().find(|s| s.id == id).unwrap();
            (own.when)(&f.settings)
        };
        assert!(is_asked(&usual, "platinum") && !is_asked(&usual, "rest"));
        let other = usual.with("works", 1.0).unwrap();
        assert!(is_asked(&other, "rest") && !is_asked(&other, "platinum"));
        assert!(!is_asked(&usual, "most"));
        assert!(is_asked(&usual.with("limited", 1.0).unwrap(), "most"));
    }
}
