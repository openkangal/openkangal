// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cavitation study: a liquid that boils where its pressure falls too low, in valves, orifices
//! and other passages (docs/design/flow-two-fluids.md).

use super::particles::{count, number};
use super::{always, ChartForm, FieldForm, Moves, Setting, Settings, StudyForm};
use super::{TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{Load, SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "cavitation";

/// On the walls: the vapour beside them, 0 to 1.
pub static VAPOUR_SHARE: FieldForm = FieldForm {
    id: "vapour_share",
    name: "ana_vapour_share",
    quantity: Q::Real,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

fn is_own(s: &Settings) -> bool {
    s.chosen("liquid") == "own"
}

const fn own(setting: Setting) -> Setting {
    Setting {
        when: is_own,
        ..setting
    }
}

pub static CAVITATION: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Cavitation",
        family: Family::Flow,
        question: "map_ask_cavitation",
        command: "ana_case_cavitation",
        prompt: "prompt_ana_case_cavitation",
        basis: Basis::Own,
        loads: Some(Load::is_of_flow),
        needs_load: Some((Load::is_of_flow, "ana_missing_opening")),
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "mass")),
            SensorKind::Form(Watched::new(ID, "vapour")),
            SensorKind::Form(Watched::new(ID, "largest")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "liquid",
            key: "f_ana_cavity_liquid",
            takes: Takes::Choice {
                ids: &["water", "own"],
                keys: &["ana_medium_water", "ana_medium_own"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: |s| !is_own(s),
            ..number(
                "temperature",
                "f_ana_cavity_temperature",
                Q::Temperature,
                [293.15, 273.16, 373.15],
            )
        },
        own(number(
            "density",
            "f_ana_liquid_density",
            Q::Density,
            [850.0, 1.0, 25_000.0],
        )),
        own(number(
            "viscosity",
            "f_ana_liquid_viscosity",
            Q::Real,
            [10.0, 1e-4, 1e7],
        )),
        // Absolute.
        own(number(
            "boils",
            "f_ana_cavity_boils",
            Q::Pressure,
            [1e-4, 0.0, 100.0],
        )),
        own(number(
            "vapour_density",
            "f_ana_cavity_vapour_density",
            Q::Density,
            [0.1, 1e-6, 1000.0],
        )),
        own(number(
            "vapour_viscosity",
            "f_ana_cavity_vapour_viscosity",
            Q::Real,
            [0.01, 1e-5, 10.0],
        )),
        number(
            "around",
            "f_ana_cavity_around",
            Q::Pressure,
            [0.101_325, 0.0, 1000.0],
        ),
        number("bore", "f_ana_cavity_bore", Q::Length, [0.0, 0.0, 1e4]),
        Setting {
            id: "compared",
            key: "f_ana_cavity_compared",
            takes: Takes::Switch(true),
            when: always,
        },
        Setting {
            id: "turbulent",
            key: "f_ana_cavity_turbulent",
            takes: Takes::Choice {
                ids: &["told", "never", "always"],
                keys: &["ana_cavity_told", "ana_cavity_never", "ana_cavity_always"],
                usual: 0,
            },
            when: always,
        },
        // In a cubic metre, as a power of ten.
        number(
            "bubbles",
            "f_ana_cavity_bubbles",
            Q::Real,
            [13.0, 6.0, 18.0],
        ),
        // µm.
        number(
            "bubble_size",
            "f_ana_cavity_bubble_size",
            Q::Real,
            [2.0, 0.01, 1000.0],
        ),
        Setting {
            id: "cells",
            key: "f_ana_flow_cells",
            takes: Takes::Choice {
                ids: &["coarse", "usual", "fine"],
                keys: &[
                    "ana_flow_cells_coarse",
                    "ana_flow_cells_usual",
                    "ana_flow_cells_fine",
                ],
                usual: 1,
            },
            when: |s| s.get("cell_size") == 0.0,
        },
        number("cell_size", "f_ana_cell_size", Q::Length, [0.0, 0.0, 1e4]),
        count("at_walls", "f_ana_cells_at_walls", [0, 0, 4]),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[&VAPOUR_SHARE],
    tables: &[TableForm {
        id: "ends",
        name: "f_ana_cavity_ends",
        columns: &[("ana_rep_name", Q::Real), ("ana_cavity_mass", Q::Real)],
        of_steps: false,
    }],
    charts: &[
        ChartForm {
            id: "mass",
            name: "f_ana_cavity_mass_chart",
            x: ("ana_axis_cavity_time", Q::Time),
            y: ("ana_cavity_mass", Q::Real),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "vapour",
            name: "f_ana_cavity_vapour_chart",
            x: ("ana_axis_cavity_time", Q::Time),
            y: ("ana_cavity_vapour", Q::Real),
            logarithmic: [false, false],
        },
    ],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        // kg/s
        told("mass", "ana_cavity_mass", "Mass Flow", Q::Real),
        // Percent.
        told("less", "ana_cavity_less", "Flow Held Back", Q::Real),
        // mm³
        told("vapour", "ana_cavity_vapour", "Vapour", Q::Real),
        // Percent.
        told(
            "largest",
            "ana_cavity_largest",
            "Largest Vapour Share",
            Q::Real,
        ),
        told(
            "discharge",
            "ana_cavity_discharge",
            "Discharge Coefficient",
            Q::Real,
        ),
        // m³/h at 1 bar.
        told("kv", "ana_cavity_kv", "Flow Coefficient Kv", Q::Real),
        told("number", "ana_cavity_number", "Cavitation Number", Q::Real),
        // Absolute.
        told(
            "lowest",
            "ana_cavity_lowest",
            "Lowest Pressure",
            Q::Pressure,
        ),
        told("fastest", "ana_liquid_fastest", "Fastest Flow", Q::Velocity),
    ],
    fields: &[
        Shown::Share,
        Shown::FlowPressure,
        Shown::Speed,
        Shown::WallShear,
    ],
    step: None,
};
