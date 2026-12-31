// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which bodies are the cells of a battery, and what they are.

use super::{asked, choice, count, number, part, warmth, ZERO};
use crate::analysis::forms::{Line, LoadForm, RowsForm, Settings, Symbol};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

const ID: &str = "battery_cells";

/// How a cell is known, by its name in files: those of the library of
/// `kangal-battery`, a table of its own, or a measured discharge.
pub const CELL_KINDS: &[&str] = &[
    "power_18650",
    "energy_21700",
    "iron_26650",
    "table",
    "measured",
];

fn is_own(s: &Settings) -> bool {
    matches!(s.chosen("cell"), "table" | "measured")
}

fn is_measured(s: &Settings) -> bool {
    s.chosen("cell") == "measured"
}

fn has_weak(s: &Settings) -> bool {
    s.count("weak") > 0
}

pub static BATTERY_CELLS: LoadForm = LoadForm {
    id: ID,
    base: "Battery Cells",
    command: "ana_battery_cells",
    faces: FacesNeeded::Bodies,
    settings: &[
        choice(
            "cell",
            "f_ana_battery_cell",
            CELL_KINDS,
            &[
                "ana_battery_power_18650",
                "ana_battery_energy_21700",
                "ana_battery_iron_26650",
                "ana_battery_by_table",
                "ana_battery_by_measurement",
            ],
        ),
        // Ah.
        asked(
            number(
                "capacity",
                "f_ana_battery_capacity",
                Q::Real,
                [5.0, 1e-3, 1e5],
            ),
            is_own,
        ),
        asked(
            number(
                "lowest",
                "f_ana_battery_lowest",
                Q::Voltage,
                [2.5, 0.1, 100.0],
            ),
            is_own,
        ),
        asked(
            number(
                "highest",
                "f_ana_battery_highest",
                Q::Voltage,
                [4.2, 0.2, 100.0],
            ),
            is_own,
        ),
        // J/K.
        asked(
            number("holds", "f_ana_battery_holds", Q::Real, [60.0, 1e-3, 1e7]),
            is_own,
        ),
        // K/W.
        asked(
            number("inside", "f_ana_battery_inside", Q::Real, [0.6, 0.0, 1e4]),
            is_own,
        ),
        asked(
            number(
                "most_current",
                "f_ana_battery_most_current",
                Q::Current,
                [0.0, 0.0, 1e6],
            ),
            is_own,
        ),
        asked(
            warmth("hottest", "f_ana_battery_hottest", ZERO + 60.0),
            is_own,
        ),
        asked(
            part("measured_from", "f_ana_battery_measured_from", 1.0),
            is_measured,
        ),
        asked(
            warmth("measured_at", "f_ana_battery_measured_at", ZERO + 25.0),
            is_measured,
        ),
        count("weak", "f_ana_battery_weak", [0, 0, 100_000]),
        asked(
            number(
                "weak_capacity",
                "f_ana_battery_weak_capacity",
                Q::Real,
                [0.9, 0.05, 2.0],
            ),
            has_weak,
        ),
        asked(
            number(
                "weak_resistance",
                "f_ana_battery_weak_resistance",
                Q::Real,
                [1.3, 0.1, 100.0],
            ),
            has_weak,
        ),
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_battery_case",
};

/// The open voltage over the charge, a line for each temperature.
fn open(rows: &[Vec<f64>]) -> Vec<Line> {
    let mut out: Vec<(f64, Line)> = Vec::new();
    for r in rows {
        let point = [r[0], r[2]];
        match out.iter_mut().find(|l| l.0 == r[1]) {
            Some((_, line)) => line.1.push(point),
            None => out.push((r[1], (format!("{} °C", r[1]), vec![point]))),
        }
    }
    let mut lines: Vec<Line> = out.into_iter().map(|l| l.1).collect();
    for l in &mut lines {
        l.1.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    lines
}

fn voltage(rows: &[Vec<f64>]) -> Vec<Line> {
    vec![(String::new(), rows.iter().map(|r| [r[0], r[2]]).collect())]
}

pub(in crate::analysis::forms) static ROWS: &[RowsForm] = &[
    // Charge in %, °C, V, mohm at once, mohm after a while, that while in s,
    // mV/K.
    RowsForm {
        of: ID,
        key: "f_ana_battery_rows_table",
        columns: 7,
        when: |s| s.chosen("cell") == "table",
        holds: |r| {
            (0.0..=100.0).contains(&r[0])
                && r[1] > -273.0
                && r[2] > 0.0
                && r[3] > 0.0
                && r[4] >= 0.0
                && r[5] > 0.0
        },
        rising: false,
        least: 2,
        axes: ["ana_axis_battery_charge", "ana_axis_battery_open"],
        lines: open,
    },
    // s, A, V.
    RowsForm {
        of: ID,
        key: "f_ana_battery_rows_measured",
        columns: 3,
        when: is_measured,
        holds: |r| r[0] >= 0.0 && r[2] > 0.0,
        rising: true,
        least: 12,
        axes: ["ana_axis_time", "ana_axis_battery_voltage"],
        lines: voltage,
    },
];
