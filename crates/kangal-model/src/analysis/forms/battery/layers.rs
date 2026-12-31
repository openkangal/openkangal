// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cell Layers study: what a cell gives, from the thickness, the pores and
//! the particles of its electrodes. Numbers alone: no body.

use super::{number, over, part, warmth, TIME, ZERO};
use crate::analysis::forms::{Moves, Setting, StudyForm, TableForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "cell_layers";

/// mm.
const fn thin(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Length, [usual, 1e-6, 10.0])
}

pub static CELL_LAYERS: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Cell Layers",
        family: Family::Heat,
        question: "map_ask_cell_layers",
        command: "ana_case_cell_layers",
        prompt: "prompt_ana_case_cell_layers",
        basis: Basis::Numbers,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "capacity")),
            SensorKind::Form(Watched::new(ID, "given")),
            SensorKind::Form(Watched::new(ID, "energy")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        thin("negative", "f_ana_layers_negative", 0.0852),
        thin("negative_radius", "f_ana_layers_negative_radius", 0.005_86),
        part("negative_active", "f_ana_layers_negative_active", 0.75),
        part("negative_pores", "f_ana_layers_negative_pores", 0.25),
        thin("positive", "f_ana_layers_positive", 0.0756),
        thin("positive_radius", "f_ana_layers_positive_radius", 0.005_22),
        part("positive_active", "f_ana_layers_positive_active", 0.665),
        part("positive_pores", "f_ana_layers_positive_pores", 0.335),
        thin("separator", "f_ana_layers_separator", 0.012),
        part("separator_pores", "f_ana_layers_separator_pores", 0.47),
        number("area", "f_ana_layers_area", Q::Area, [102_700.0, 1.0, 1e12]),
        // mohm.
        number(
            "contacts",
            "f_ana_layers_contacts",
            Q::Real,
            [5.0, 0.0, 1e6],
        ),
        number(
            "lowest",
            "f_ana_battery_lowest",
            Q::Voltage,
            [2.5, 2.0, 4.0],
        ),
        number(
            "highest",
            "f_ana_battery_highest",
            Q::Voltage,
            [4.2, 3.0, 4.4],
        ),
        // Times the capacity in an hour.
        number("rate", "f_ana_layers_rate", Q::Real, [1.0, 0.01, 10.0]),
        number(
            "charging",
            "f_ana_layers_charging",
            Q::Real,
            [0.5, 0.0, 10.0],
        ),
        warmth("warmth", "f_ana_layers_warmth", ZERO + 25.0),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "rates",
            name: "f_ana_layers_rates",
            columns: &[
                ("ana_col_layers_rate", Q::Real),
                ("ana_col_battery_given", Q::Real),
                ("ana_col_battery_energy", Q::Energy),
                ("ana_col_layers_mean", Q::Voltage),
                ("ana_col_battery_heat", Q::Power),
                ("ana_col_layers_salt", Q::Real),
            ],
            of_steps: false,
        },
        // In the columns the cells of a pack take a table in.
        TableForm {
            id: "circuit",
            name: "f_ana_layers_circuit",
            columns: &[
                ("ana_col_layers_charge", Q::Real),
                ("ana_col_layers_warmth", Q::Real),
                ("ana_col_layers_open", Q::Real),
                ("ana_col_layers_series", Q::Real),
                ("ana_col_layers_slow", Q::Real),
                ("ana_col_layers_time", Q::Real),
                ("ana_col_layers_entropy", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        over(
            "voltage",
            "f_ana_layers_voltage_chart",
            ("ana_axis_layers_given", Q::Real),
            ("ana_axis_battery_voltage", Q::Voltage),
        ),
        over(
            "negative",
            "f_ana_layers_negative_chart",
            TIME,
            ("ana_axis_layers_negative", Q::Voltage),
        ),
    ],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("capacity", "ana_layers_capacity", "Capacity, Ah", Q::Real),
        told(
            "given",
            "ana_layers_given",
            "Given at the Rate, Ah",
            Q::Real,
        ),
        told("energy", "ana_battery_energy", "Energy Given", Q::Energy),
        told("mean", "ana_layers_mean", "Mean Voltage", Q::Voltage),
        told("heat", "ana_battery_heat", "Mean Heat", Q::Power),
        told("lasts", "ana_battery_lasts", "Time to the End", Q::Time),
    ],
    fields: &[],
    step: None,
};
