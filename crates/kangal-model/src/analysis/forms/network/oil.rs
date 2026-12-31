// SPDX-License-Identifier: AGPL-3.0-or-later
//! Oil hydraulics: cylinders, the valve that steers them, pumps and motors by the volume of
//! a turn, and a valve that keeps a flow.

use super::machines::{RATIO, RUNNING, SHAFT};
use super::*;

/// Per cent of the volume at one atmosphere that is air in bubbles.
pub(super) const AIR_SHARE: Setting = only(
    |s| matches!(s.chosen("fluid"), "oil" | "liquid"),
    number(
        "air_share",
        "f_ana_net_air_share",
        Q::Real,
        [0.0, 0.0, 50.0],
    ),
);

pub(super) static CYLINDER: LoadForm = component(
    "net_cylinder",
    "Cylinder",
    "ana_net_cylinder",
    &[
        count("point", "f_ana_net_pushes_out", [1, 0, MOST]),
        count("second", "f_ana_net_pushes_in", [2, 0, MOST]),
        number("bore", "f_ana_net_bore", Q::Length, [50.0, 1e-3, 1e5]),
        number("rod", "f_ana_net_rod", Q::Length, [30.0, 0.0, 1e5]),
        number("back_rod", "f_ana_net_back_rod", Q::Length, [0.0, 0.0, 1e5]),
        number("stroke", "f_ana_net_stroke", Q::Length, [300.0, 1e-3, 1e6]),
        number("starts", "f_ana_net_rod_starts", Q::Length, [0.0, 0.0, 1e6]),
        number(
            "stays",
            "f_ana_net_volume_stays",
            Q::Volume,
            [20_000.0, 1e-3, 1e12],
        ),
        number(
            "pressure",
            "f_ana_net_pressure_start",
            Q::Pressure,
            [1.0, 1e-6, 1e4],
        ),
        number(
            "second_pressure",
            "f_ana_net_second_pressure",
            Q::Pressure,
            [1.0, 1e-6, 1e4],
        ),
        TEMPERATURE,
        number("mass", "f_ana_net_moved_mass", Q::Mass, [50.0, 1e-6, 1e9]),
        OVER_TIME,
        only(
            |s| !s.is_on("over_time"),
            number("load", "f_ana_net_rod_load", Q::Force, [0.0, -1e12, 1e12]),
        ),
        // N/mm and N s/mm.
        number("spring", "f_ana_net_spring", Q::Real, [0.0, 0.0, 1e9]),
        number("damping", "f_ana_net_rod_damping", Q::Real, [0.0, 0.0, 1e9]),
        number("rubs", "f_ana_net_rubs", Q::Force, [0.0, 0.0, 1e9]),
        number("sticks", "f_ana_net_sticks", Q::Force, [0.0, 0.0, 1e9]),
        only(
            |s| s.get("sticks") > s.get("rubs"),
            number("fades", "f_ana_net_fades", Q::Velocity, [50.0, 1e-3, 1e6]),
        ),
        // Litres a minute at 100 bar.
        number("leak", "f_ana_net_leak", Q::Real, [0.0, 0.0, 1e6]),
    ],
);

fn is_told(s: &Settings) -> bool {
    s.count("controller") == 0
}

pub(super) static FOUR_WAY: LoadForm = component(
    "net_four_way",
    "Four-Way Valve",
    "ana_net_four_way",
    &[
        count("supply", "f_ana_net_supply", [1, 1, MOST]),
        count("tank", "f_ana_net_to_tank", [2, 1, MOST]),
        count("first", "f_ana_net_way_a", [3, 1, MOST]),
        count("second", "f_ana_net_way_b", [4, 1, MOST]),
        number("kv", "f_ana_net_edge_kv", Q::Real, [1.0, 1e-9, 1e9]),
        number("lap", "f_ana_net_lap", Q::Real, [0.0, -0.9, 0.9]),
        CONTROLLER,
        only(is_told, OVER_TIME),
        only(
            |s| is_told(s) && !s.is_on("over_time"),
            number("spool", "f_ana_net_spool", Q::Real, [1.0, -1.0, 1.0]),
        ),
        number(
            "frequency",
            "f_ana_net_spool_frequency",
            Q::Frequency,
            [50.0, 1e-3, 1e5],
        ),
        number(
            "damping",
            "f_ana_net_spool_damping",
            Q::Real,
            [0.8, 0.01, 10.0],
        ),
    ],
);

pub(super) static GEARED: LoadForm = component(
    "net_oil_pump",
    "Oil Pump or Motor",
    "ana_net_oil_pump",
    &[
        FROM,
        TO,
        number(
            "volume",
            "f_ana_net_turn_volume",
            Q::Volume,
            [10_000.0, 1e-3, 1e12],
        ),
        number("leak", "f_ana_net_leak", Q::Real, [0.0, 0.0, 1e6]),
        number("drag", "f_ana_net_own_drag", Q::Moment, [0.0, 0.0, 1e9]),
        SHAFT,
        RATIO,
        RUNNING,
    ],
);

pub(super) static FLOW_VALVE: LoadForm = component(
    "net_flow_valve",
    "Flow Control Valve",
    "ana_net_flow_valve",
    &[
        FROM,
        TO,
        number("litres", "f_ana_net_kept_flow", Q::Real, [10.0, 1e-9, 1e9]),
        number(
            "least",
            "f_ana_net_least_drop",
            Q::Pressure,
            [0.5, 1e-6, 1e3],
        ),
        OVER_TIME,
        only(
            |s| !s.is_on("over_time"),
            number("opening", "f_ana_net_opening", Q::Real, [1.0, 0.0, 1.0]),
        ),
        CONTROLLER,
    ],
);

/// Valves that listen to a pressure and not to the difference across them.
pub(super) fn listens(s: &Settings) -> bool {
    matches!(s.chosen("acts"), "reducing" | "sequence" | "counter")
}
