// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables typed for components: courses over time, the curve of a pump,
//! the maps of a compressor and a turbine. The units of the columns are
//! named by the text of the row; pressures in MPa, temperatures in K,
//! speeds in turns a minute.

use crate::analysis::forms::{Line, RowsForm, Settings};

/// A course over time of a component, which its own setting asks for.
const fn course(
    of: &'static str,
    key: &'static str,
    axis: &'static str,
    when: fn(&Settings) -> bool,
    holds: fn(&[f64]) -> bool,
) -> RowsForm {
    RowsForm {
        of,
        key,
        columns: 2,
        when,
        holds,
        rising: true,
        least: 1,
        axes: ["ana_axis_time", axis],
        lines: over_time,
    }
}

/// It stays as it is from the last time on.
fn over_time(rows: &[Vec<f64>]) -> Vec<Line> {
    let mut points: Vec<[f64; 2]> = rows.iter().map(|r| [r[0], r[1]]).collect();
    if let Some(&[at, value]) = points.last() {
        points.push([at * 1.1, value]);
    }
    vec![(String::new(), points)]
}

fn is_time(r: &[f64]) -> bool {
    r[0] >= 0.0
}

fn is_above_zero(r: &[f64]) -> bool {
    is_time(r) && r[1] > 0.0
}

fn is_not_below(r: &[f64]) -> bool {
    is_time(r) && r[1] >= 0.0
}

fn is_part(r: &[f64]) -> bool {
    is_time(r) && (0.0..=1.0).contains(&r[1])
}

fn asks(s: &Settings) -> bool {
    s.is_on("over_time")
}

/// The first two columns of a pump's curve.
fn curve(rows: &[Vec<f64>]) -> Vec<Line> {
    let mut points: Vec<[f64; 2]> = rows.iter().map(|r| [r[0], r[1]]).collect();
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    vec![(String::new(), points)]
}

/// A line for each speed: pressure ratio over flow.
fn map(rows: &[Vec<f64>]) -> Vec<Line> {
    let mut out: Vec<(f64, Line)> = Vec::new();
    for r in rows {
        let point = [r[1], r[2]];
        match out.iter_mut().find(|l| l.0 == r[0]) {
            Some((_, line)) => line.1.push(point),
            None => out.push((r[0], (format!("{} 1/min", r[0]), vec![point]))),
        }
    }
    let mut lines: Vec<Line> = out.into_iter().map(|l| l.1).collect();
    for l in &mut lines {
        l.1.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    lines
}

const fn machine_map(of: &'static str) -> RowsForm {
    RowsForm {
        of,
        key: "f_ana_net_map",
        columns: 4,
        when: |s| s.chosen("known") == "map",
        holds: |r| r[0] > 0.0 && r[1] > 0.0 && r[2] >= 1.0 && r[3] > 0.0 && r[3] <= 1.0,
        rising: false,
        least: 2,
        axes: ["ana_net_axis_flow", "ana_net_axis_ratio"],
        lines: map,
    }
}

pub(in crate::analysis::forms) static ROWS: &[RowsForm] = &[
    course(
        "net_open_end",
        "f_ana_net_rows_pressure",
        "ana_net_axis_pressure",
        |s| s.chosen("changes") == "pressure",
        is_above_zero,
    ),
    course(
        "net_open_end",
        "f_ana_net_rows_temperature",
        "ana_net_axis_temperature",
        |s| s.chosen("changes") == "temperature",
        is_above_zero,
    ),
    course(
        "net_source",
        "f_ana_net_rows_flow",
        "ana_net_axis_flow",
        asks,
        is_time,
    ),
    course(
        "net_valve",
        "f_ana_net_rows_opening",
        "ana_net_axis_part",
        asks,
        is_part,
    ),
    course(
        "net_heater",
        "f_ana_net_rows_power",
        "ana_net_axis_power",
        |s| asks(s) && s.chosen("by") == "power",
        is_time,
    ),
    course(
        "net_heater",
        "f_ana_net_rows_fuel",
        "ana_net_axis_flow",
        |s| asks(s) && s.chosen("by") == "fuel",
        is_not_below,
    ),
    course(
        "net_shaft",
        "f_ana_net_rows_speed",
        "ana_net_axis_speed",
        |s| s.chosen("turns") == "course",
        is_not_below,
    ),
    course(
        "net_motor",
        "f_ana_net_rows_part",
        "ana_net_axis_part",
        asks,
        is_not_below,
    ),
    course(
        "net_controller",
        "f_ana_net_rows_temperature",
        "ana_net_axis_temperature",
        |s| asks(s) && s.chosen("senses") == "temperature",
        is_above_zero,
    ),
    course(
        "net_controller",
        "f_ana_net_rows_pressure",
        "ana_net_axis_pressure",
        |s| asks(s) && s.chosen("senses") == "pressure",
        is_above_zero,
    ),
    course(
        "net_controller",
        "f_ana_net_rows_flow",
        "ana_net_axis_flow",
        |s| asks(s) && s.chosen("senses") == "flow",
        is_time,
    ),
    course(
        "net_controller",
        "f_ana_net_rows_speed",
        "ana_net_axis_speed",
        |s| asks(s) && s.chosen("senses") == "speed",
        is_not_below,
    ),
    course(
        "net_controller",
        "f_ana_net_rows_above",
        "ana_net_axis_above",
        |s| asks(s) && s.chosen("senses") == "above_boiling",
        is_time,
    ),
    course(
        "net_cylinder",
        "f_ana_net_rows_load",
        "ana_net_axis_load",
        asks,
        is_time,
    ),
    course(
        "net_four_way",
        "f_ana_net_rows_spool",
        "ana_net_axis_spool",
        |s| s.count("controller") == 0 && asks(s),
        |r| is_time(r) && (-1.0..=1.0).contains(&r[1]),
    ),
    course(
        "net_flow_valve",
        "f_ana_net_rows_opening",
        "ana_net_axis_part",
        asks,
        is_part,
    ),
    super::boiling::ROWS,
    course(
        "net_heat_path",
        "f_ana_net_rows_temperature",
        "ana_net_axis_temperature",
        |s| asks(s) && s.chosen("with") == "outside",
        is_above_zero,
    ),
    RowsForm {
        of: "net_metal",
        key: "f_ana_net_rows_capacity",
        columns: 2,
        when: |s| s.chosen("capacity") == "table",
        holds: |r| r[0] > 0.0 && r[1] > 0.0,
        rising: true,
        least: 1,
        axes: ["ana_net_axis_temperature", "ana_net_axis_capacity"],
        lines: curve,
    },
    RowsForm {
        of: "net_pump",
        key: "f_ana_net_rows_head",
        columns: 3,
        when: |s| s.chosen("known") == "curve" && s.chosen("gives") == "head",
        holds: |r| r[0] >= 0.0 && (0.0..=1.0).contains(&r[2]),
        rising: false,
        least: 2,
        axes: ["ana_net_axis_volume_flow", "ana_net_axis_head"],
        lines: curve,
    },
    RowsForm {
        of: "net_pump",
        key: "f_ana_net_rows_gain",
        columns: 3,
        when: |s| s.chosen("known") == "curve" && s.chosen("gives") == "pressure",
        holds: |r| r[0] >= 0.0 && (0.0..=1.0).contains(&r[2]),
        rising: false,
        least: 2,
        axes: ["ana_net_axis_volume_flow", "ana_net_axis_gain"],
        lines: curve,
    },
    machine_map("net_compressor"),
    machine_map("net_turbine"),
];
