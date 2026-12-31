// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow and Structure study: a flow bends the parts it passes, and finds other walls then
//! (docs/design/flow-structure.md).

use super::stream_rows::*;
use super::{always, Setting, Settings, Takes};
use super::{ChartForm, Moves, StudyForm, TableForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Family, Held, Kind, Shows};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "flow_structure";

fn runs(s: &Settings) -> bool {
    s.is_on("over_time")
}

pub static FLOW_STRUCTURE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Flow and Structure",
        family: Family::Flow,
        question: "map_ask_flow_structure",
        command: "ana_case_flow_structure",
        prompt: "prompt_ana_case_flow_structure",
        held: Held::Must,
        restraints: |r| !r.is_of_rotor() && !r.is_of_point() && !r.is_of_a_cut(),
        loads: Some(|l| l.is_of_structure() || l.is_of_flow()),
        has_values: |m| m.young_modulus > 0.0,
        needing: |_| Some(Needs::of(Needing::Static)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::MaxDisplacement,
            SensorKind::MaxVonMises,
            SensorKind::Form(Watched::new(ID, "loss")),
            SensorKind::Form(Watched::new(ID, "flow")),
            SensorKind::Form(Watched::new(ID, "force")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        PLACE,
        FLUID,
        DENSITY,
        VISCOSITY,
        SPEED,
        TOWARD,
        GROUND,
        SWIRLS,
        CELLS,
        CELL_SIZE,
        AT_WALLS,
        ROUNDS,
        count("rounds", "f_ana_fsi_rounds", [20, 1, 200]),
        Setting {
            id: "over_time",
            key: "f_ana_flow_over_time",
            takes: Takes::Switch(false),
            when: always,
        },
        Setting {
            when: runs,
            ..number("time", "f_ana_fsi_time", Q::Time, [1.0, 1e-9, 1e6])
        },
        Setting {
            when: runs,
            ..count("steps", "f_ana_flow_steps", [200, 2, 100_000])
        },
        Setting {
            when: runs,
            ..count("kept", "f_ana_flow_kept", [20, 1, 1000])
        },
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "against",
            name: "f_ana_fsi_against",
            columns: &[
                ("ana_rep_name", Q::Real),
                ("ana_col_fsi_stiff", Q::Real),
                ("ana_col_fsi_bent", Q::Real),
                ("ana_col_fsi_change", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "rounds",
            name: "f_ana_fsi_settling",
            columns: &[
                ("ana_col_fsi_round", Q::Real),
                ("ana_col_fsi_displacement", Q::Length),
                ("ana_col_fsi_left", Q::Length),
                ("ana_col_fsi_force", Q::Force),
            ],
            of_steps: false,
        },
        TableForm {
            id: "moments",
            name: "f_ana_fsi_moments",
            columns: &[
                ("ana_axis_fsi_time", Q::Time),
                ("ana_col_fsi_displacement", Q::Length),
                ("ana_max_von_mises", Q::Pressure),
                ("ana_col_fsi_force", Q::Force),
            ],
            of_steps: true,
        },
    ],
    charts: &[
        ChartForm {
            id: "settling",
            name: "f_ana_fsi_settling",
            x: ("ana_col_fsi_round", Q::Real),
            y: ("ana_col_fsi_left", Q::Length),
            logarithmic: [false, true],
        },
        ChartForm {
            id: "place",
            name: "f_ana_fsi_course",
            x: ("ana_axis_fsi_time", Q::Time),
            y: ("ana_col_fsi_place", Q::Length),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "force",
            name: "f_ana_fsi_forces",
            x: ("ana_axis_fsi_time", Q::Time),
            y: ("ana_col_fsi_force", Q::Force),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "loss",
            name: "f_ana_fsi_losses",
            x: ("ana_axis_fsi_time", Q::Time),
            y: ("ana_fsi_loss", Q::SoundPressure),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Loaded,
    sized: true,
};

/// Pa stand in the unit of a sound.
static GIVES: Gives = Gives {
    numbers: &[
        told(
            "max_displacement",
            "ana_max_displacement",
            "Largest Displacement",
            Q::Length,
        ),
        told(
            "one_way",
            "ana_fsi_one_way",
            "Displacement by the Flow past the Stiff Part",
            Q::Length,
        ),
        told(
            "max_von_mises",
            "ana_max_von_mises",
            "Largest von Mises",
            Q::Pressure,
        ),
        told(
            "loss",
            "ana_fsi_loss",
            "Loss of Total Pressure",
            Q::SoundPressure,
        ),
        told(
            "loss_stiff",
            "ana_fsi_loss_stiff",
            "Loss past the Stiff Part",
            Q::SoundPressure,
        ),
        // l/min.
        told("flow", "ana_fsi_flow", "Flow", Q::Real),
        told(
            "flow_stiff",
            "ana_fsi_flow_stiff",
            "Flow past the Stiff Part",
            Q::Real,
        ),
        told("force", "ana_fsi_force", "Force of the Flow", Q::Force),
        told(
            "force_stiff",
            "ana_fsi_force_stiff",
            "Force on the Stiff Part",
            Q::Force,
        ),
        told("left", "ana_fsi_left", "Not Reached", Q::Length),
        told(
            "beats",
            "ana_fsi_beats",
            "Frequency of the Swing",
            Q::Frequency,
        ),
        told("mean", "ana_fsi_mean", "Mean Displacement There", Q::Length),
        told("half", "ana_fsi_half", "Swing to Each Side", Q::Length),
    ],
    fields: &[
        Shown::Displacement,
        Shown::VonMises,
        Shown::FlowPressure,
        Shown::WallShear,
        Shown::Speed,
    ],
    step: Some(("ana_axis_fsi_time", Q::Time)),
};
