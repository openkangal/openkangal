// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conductor Matrix: resistances, inductances and capacitances of
//! conductors, and the wave impedance of a line of two.

use super::super::room::{CUT_X, CUT_Y, CUT_Z, SIZE};
use super::{has_values, AROUND, Q};
use crate::analysis::forms::{
    FieldForm, FieldId, LoadForm, Moves, StudyForm, Symbol, TableForm, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "conductors";

const fn end(
    id: &'static str,
    base: &'static str,
    command: &'static str,
    symbol: Symbol,
) -> LoadForm {
    LoadForm {
        id,
        base,
        command,
        faces: FacesNeeded::Some,
        settings: &[],
        idle_without: &[],
        symbol,
        no_study: "err_ana_no_conductor_case",
    }
}

/// The end of a conductor a current of 1 A comes in through.
pub static CONDUCTOR_START: LoadForm = end(
    "conductor_start",
    "Conductor Start",
    "ana_conductor_start",
    Symbol::Into,
);
/// Where all of these currents leave.
pub static CONDUCTOR_END: LoadForm = end(
    "conductor_end",
    "Conductor End",
    "ana_conductor_end",
    Symbol::OutOf,
);

const fn field(id: &'static str, name: &'static str, quantity: Q, is_directed: bool) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size: is_directed,
        is_directed,
        small_is_bad: false,
    }
}

static VOLTAGE: FieldForm = field(
    "conductor_voltage",
    "ana_conductor_voltage",
    Q::Voltage,
    false,
);
static ELECTRIC: FieldForm = field(
    "conductor_electric",
    "ana_conductor_electric",
    Q::ElectricField,
    true,
);

pub static CONDUCTORS: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Conductor Matrix",
        family: Family::Electric,
        question: "map_ask_conductors",
        command: "ana_case_conductors",
        prompt: "prompt_ana_case_conductors",
        basis: Basis::Own,
        loads: Some(|l| l.is_form(CONDUCTOR_START.id) || l.is_form(CONDUCTOR_END.id)),
        has_values,
        needing: |_| Some(Needs::of(Needing::Waves)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "between")),
            SensorKind::Form(Watched::new(ID, "line_impedance")),
            SensorKind::Form(Watched::new(ID, "largest_resistance")),
        ],
        first_sensors: 1,
        refines: true,
        ..PLAIN
    },
    settings: &[AROUND, SIZE, CUT_X, CUT_Y, CUT_Z],
    list: None,
    joints: false,
    loads: &[&CONDUCTOR_START, &CONDUCTOR_END],
    fields: &[&VOLTAGE, &ELECTRIC],
    tables: &[
        TableForm {
            id: "conductor_capacitances",
            name: "f_ana_conductor_capacitances",
            columns: &[
                ("ana_col_conductor", Q::Real),
                ("ana_col_conductor_other", Q::Real),
                ("ana_col_conductor_between", Q::Capacitance),
                ("ana_col_conductor_maxwell", Q::Capacitance),
            ],
            of_steps: false,
        },
        TableForm {
            id: "conductor_inductances",
            name: "f_ana_conductor_inductances",
            columns: &[
                ("ana_col_conductor", Q::Real),
                ("ana_col_conductor_other", Q::Real),
                ("ana_col_conductor_inductance", Q::Inductance),
                ("ana_col_conductor_coupling", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "conductor_resistances",
            name: "f_ana_conductor_resistances",
            columns: &[
                ("ana_col_conductor", Q::Real),
                ("ana_col_conductor_resistance", Q::Resistance),
            ],
            of_steps: false,
        },
    ],
    charts: &[],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "between",
            "ana_conductor_pair",
            "Capacitance",
            Q::Capacitance,
        ),
        told(
            "loop_inductance",
            "ana_conductor_loop",
            "Loop Inductance",
            Q::Inductance,
        ),
        told(
            "largest_resistance",
            "ana_conductor_resistance",
            "Largest Resistance",
            Q::Resistance,
        ),
        told(
            "line_impedance",
            "ana_conductor_line",
            "Wave Impedance",
            Q::Resistance,
        ),
        told(
            "line_permittivity",
            "ana_conductor_permittivity",
            "Effective Permittivity",
            Q::Real,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&VOLTAGE)),
        Shown::Form(FieldId(&ELECTRIC)),
    ],
    step: None,
};
