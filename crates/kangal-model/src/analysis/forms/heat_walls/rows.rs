// SPDX-License-Identifier: AGPL-3.0-or-later
//! The running schedules of these loads (docs/patterns/study-kinds.md): s,
//! 1/min, kg/s, K, MPa, W/(m²·K), kg/(m²·s).

use super::fluid::is_air;
use super::turning::is_bore;
use super::{cooled, cooling, more, regulated, turning};
use crate::analysis::forms::{always, Line, RowsForm, Settings};

const fn schedule(
    of: &'static str,
    key: &'static str,
    columns: usize,
    axis: &'static str,
    when: fn(&Settings) -> bool,
    holds: fn(&[f64]) -> bool,
) -> RowsForm {
    RowsForm {
        of,
        key,
        columns,
        when,
        holds,
        rising: true,
        least: 1,
        axes: ["ana_axis_time", axis],
        lines: first,
    }
}

/// Its first value over time; the others have other units.
fn first(rows: &[Vec<f64>]) -> Vec<Line> {
    let points = rows.iter().map(|r| [r[0], r[1]]).collect();
    vec![(String::new(), points)]
}

/// Time, any speed, and what is above 0: temperature, pressure.
fn turns(r: &[f64]) -> bool {
    r[0] >= 0.0 && r[2..].iter().all(|v| *v > 0.0)
}

fn flows(r: &[f64]) -> bool {
    turns(r) && r[1] >= 0.0
}

fn cools(r: &[f64]) -> bool {
    r[0] >= 0.0 && r[1] >= 0.0 && r[2] > 0.0 && r[3] > 0.0 && r[4] >= 0.0
}

/// A temperature, K, and what belongs to it, 0 or more.
fn by_warmth(r: &[f64]) -> bool {
    r[0] > 0.0 && r[1] >= 0.0
}

/// How thick, how well it conducts, how heavy and what it stores; what stores
/// nothing has 0.
fn is_layer(r: &[f64]) -> bool {
    r[0] > 0.0 && r[1] > 0.0 && r[2] >= 0.0 && r[3] >= 0.0
}

fn asks(s: &Settings) -> bool {
    s.is_on("over_time")
}

pub(in crate::analysis::forms) static ROWS: &[RowsForm] = &[
    schedule(
        turning::ID,
        "f_ana_turn_rows_air",
        4,
        "ana_axis_turns",
        |s| asks(s) && !is_bore(s) && is_air(s),
        turns,
    ),
    schedule(
        turning::ID,
        "f_ana_turn_rows",
        3,
        "ana_axis_turns",
        |s| asks(s) && !is_bore(s) && !is_air(s),
        turns,
    ),
    schedule(
        turning::ID,
        "f_ana_turn_rows_flow_air",
        4,
        "ana_axis_mass_flow",
        |s| asks(s) && is_bore(s) && is_air(s),
        flows,
    ),
    schedule(
        turning::ID,
        "f_ana_turn_rows_flow",
        3,
        "ana_axis_mass_flow",
        |s| asks(s) && is_bore(s) && !is_air(s),
        flows,
    ),
    schedule(
        cooled::ID,
        "f_ana_cooled_rows",
        5,
        "ana_axis_gas_film",
        asks,
        cools,
    ),
    RowsForm {
        axes: ["ana_axis_warmth", "ana_axis_part"],
        ..schedule(
            regulated::ID,
            "f_ana_reg_rows",
            2,
            "ana_axis_part",
            regulated::has_table,
            by_warmth,
        )
    },
    RowsForm {
        axes: ["ana_axis_warmth", "ana_axis_gas_film"],
        ..schedule(
            more::FILM,
            "f_ana_film_rows",
            2,
            "ana_axis_gas_film",
            always,
            by_warmth,
        )
    },
    schedule(
        more::RUBBING,
        "f_ana_rub_rows",
        3,
        "ana_axis_pressing",
        asks,
        |r| r.iter().all(|v| *v >= 0.0),
    ),
    // l/s, Pa
    RowsForm {
        least: 2,
        axes: ["ana_axis_fan_flow", "ana_axis_fan_pressure"],
        ..schedule(
            cooling::ITEM,
            "f_ana_cool_rows",
            2,
            "ana_axis_fan_pressure",
            cooling::has_fan,
            |r| r.iter().all(|v| *v >= 0.0),
        )
    },
    RowsForm {
        rising: false,
        axes: ["ana_axis_thickness", "ana_axis_conductivity"],
        ..schedule(
            more::LAYERS,
            "f_ana_layers_rows",
            4,
            "ana_axis_conductivity",
            always,
            is_layer,
        )
    },
];
