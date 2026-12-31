// SPDX-License-Identifier: AGPL-3.0-or-later
//! Coils joined to a source of voltage: the item both kinds of magnetic
//! field have (docs/design/electro.md, "Coils in circuits").

use super::room::{choice, number};
use super::{always, LoadForm, Setting, Symbol, TableForm, Takes};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

pub(super) const CIRCUIT_ID: &str = "circuit";
pub(super) const STEADY_ID: &str = "steady_circuit";

/// V.
const HIGHEST: f64 = 1e9;

const JOINED: Setting = choice(
    "joined",
    "f_ana_circuit_joined",
    &["row", "beside"],
    &["ana_circuit_row", "ana_circuit_beside"],
);
const RESISTANCE: Setting = number(
    "resistance",
    "f_ana_circuit_resistance",
    Q::Resistance,
    [0.0, 0.0, 1e12],
);

/// Of a coil: a circuit goes through it the other way round.
pub(super) const TURNED: Setting = Setting {
    id: "turned",
    key: "f_ana_coil_turned",
    takes: Takes::Switch(false),
    when: always,
};

pub(super) static CIRCUIT: LoadForm = LoadForm {
    id: CIRCUIT_ID,
    base: "Circuit",
    command: "ana_circuit",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "voltage",
            "f_ana_circuit_effective",
            Q::Voltage,
            [230.0, 0.0, HIGHEST],
        ),
        number("ahead", "f_ana_ahead", Q::Real, [0.0, -360.0, 360.0]),
        JOINED,
        RESISTANCE,
        number(
            "inductance",
            "f_ana_circuit_inductance",
            Q::Inductance,
            [0.0, 0.0, 1e9],
        ),
        // 0: there is none.
        number(
            "capacitance",
            "f_ana_circuit_capacitance",
            Q::Capacitance,
            [0.0, 0.0, 1e15],
        ),
    ],
    // Closed without a voltage it still lets the others drive a current.
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_alternating_case",
};

pub(super) static STEADY_CIRCUIT: LoadForm = LoadForm {
    id: STEADY_ID,
    base: "Steady Circuit",
    command: "ana_steady_circuit",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "voltage",
            "f_ana_circuit_voltage",
            Q::Voltage,
            [12.0, -HIGHEST, HIGHEST],
        ),
        JOINED,
        RESISTANCE,
    ],
    idle_without: &["voltage"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_magnetic_case",
};

pub(super) const TABLE: TableForm = TableForm {
    id: "circuits",
    name: "f_ana_circuit_table",
    columns: &[
        ("ana_col_circuit", Q::Real),
        ("ana_col_voltage", Q::Voltage),
        ("ana_col_effective", Q::Current),
        ("ana_col_ahead", Q::Real),
        ("ana_col_source_power", Q::Power),
        ("ana_col_power_factor", Q::Real),
        ("ana_col_swings_at", Q::Frequency),
    ],
    of_steps: false,
};
