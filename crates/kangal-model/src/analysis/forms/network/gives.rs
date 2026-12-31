// SPDX-License-Identifier: AGPL-3.0-or-later
//! What comes out of a Flow Network.

use super::Q;
use crate::analysis::forms::{ChartForm, TableForm};
use crate::analysis::gives::{told, Gives};

pub(super) static GIVES: Gives = Gives {
    numbers: &[
        told(
            "largest_pressure",
            "ana_net_largest_pressure",
            "Largest Pressure",
            Q::Pressure,
        ),
        told(
            "lowest_pressure",
            "ana_net_lowest_pressure",
            "Lowest Pressure",
            Q::Pressure,
        ),
        told(
            "hottest",
            "ana_net_hottest",
            "Highest Temperature",
            Q::Temperature,
        ),
        told(
            "coldest",
            "ana_net_coldest",
            "Lowest Temperature",
            Q::Temperature,
        ),
        told(
            "largest_flow",
            "ana_net_largest_flow",
            "Largest Flow",
            Q::Real,
        ),
        told(
            "power_taken",
            "ana_net_power_taken",
            "Power Taken by Machines",
            Q::Power,
        ),
        told(
            "largest_speed",
            "ana_net_largest_speed",
            "Largest Speed",
            Q::AngularVelocity,
        ),
        told(
            "surge_margin",
            "ana_net_surge_margin",
            "Smallest Surge Margin",
            Q::Real,
        ),
        told(
            "axial_thrust",
            "ana_net_axial_thrust",
            "Largest Axial Thrust",
            Q::Force,
        ),
        told(
            "hottest_metal",
            "ana_net_hottest_metal",
            "Hottest Metal",
            Q::Temperature,
        ),
        told(
            "smallest_gap",
            "ana_net_smallest_gap",
            "Smallest Clearance",
            Q::Length,
        ),
        told(
            "fastest_rod",
            "ana_net_fastest_rod",
            "Fastest Rod",
            Q::Velocity,
        ),
    ],
    fields: &[],
    step: None,
};

const NAME: (&str, Q) = ("ana_net_col_name", Q::Real);

pub(super) const TABLES: &[TableForm] = &[
    TableForm {
        id: "points",
        name: "ana_net_table_points",
        columns: &[
            NAME,
            ("ana_net_col_pressure", Q::Pressure),
            ("ana_net_col_temperature", Q::Temperature),
            ("ana_net_col_outside", Q::Real),
            ("ana_net_col_least_pressure", Q::Pressure),
            ("ana_net_col_most_pressure", Q::Pressure),
            ("ana_net_col_most_temperature", Q::Temperature),
        ],
        of_steps: false,
    },
    TableForm {
        id: "boiling",
        name: "ana_net_table_boiling",
        columns: &[
            NAME,
            ("ana_net_col_vapour", Q::Real),
            ("ana_net_col_boils_at", Q::Temperature),
            ("ana_net_col_above", Q::TemperatureDifference),
            // kJ/kg.
            ("ana_net_col_enthalpy", Q::Real),
        ],
        of_steps: false,
    },
    TableForm {
        id: "rods",
        name: "ana_net_table_rods",
        columns: &[
            NAME,
            ("ana_net_col_place", Q::Length),
            ("ana_net_col_rod_speed", Q::Velocity),
            ("ana_net_col_fastest", Q::Velocity),
            ("ana_net_col_pushed", Q::Force),
        ],
        of_steps: false,
    },
    TableForm {
        id: "flows",
        name: "ana_net_table_flows",
        columns: &[
            NAME,
            ("ana_net_col_flow", Q::Real),
            ("ana_net_col_lost", Q::Pressure),
            ("ana_net_col_velocity", Q::Velocity),
            ("ana_net_col_reynolds", Q::Real),
            ("ana_net_col_heat", Q::Power),
            ("ana_net_col_jet", Q::Force),
            ("ana_net_col_remark", Q::Real),
        ],
        of_steps: false,
    },
    TableForm {
        id: "machines",
        name: "ana_net_table_machines",
        columns: &[
            NAME,
            ("ana_net_col_speed", Q::AngularVelocity),
            ("ana_net_col_torque", Q::Moment),
            ("ana_net_col_power", Q::Power),
            ("ana_net_col_ratio", Q::Real),
            ("ana_net_col_efficiency", Q::Real),
            ("ana_net_col_margin", Q::Real),
            ("ana_net_col_thrust", Q::Force),
        ],
        of_steps: false,
    },
    TableForm {
        id: "shafts",
        name: "ana_net_table_shafts",
        columns: &[
            NAME,
            ("ana_net_col_speed", Q::AngularVelocity),
            ("ana_net_col_driven", Q::Moment),
            ("ana_net_col_braked", Q::Moment),
            ("ana_net_col_wanted", Q::Power),
            ("ana_net_col_thrust", Q::Force),
        ],
        of_steps: false,
    },
    TableForm {
        id: "metal",
        name: "ana_net_table_metal",
        columns: &[
            NAME,
            ("ana_net_col_temperature", Q::Temperature),
            ("ana_net_col_least_temperature", Q::Temperature),
            ("ana_net_col_most_temperature", Q::Temperature),
            ("ana_net_col_when_hottest", Q::Time),
        ],
        of_steps: false,
    },
    TableForm {
        id: "heat_paths",
        name: "ana_net_table_heat_paths",
        columns: &[NAME, ("ana_net_col_given_off", Q::Power)],
        of_steps: false,
    },
    TableForm {
        id: "gases",
        name: "ana_net_table_gases",
        columns: &[
            NAME,
            ("ana_net_col_gas", Q::Real),
            ("ana_net_col_share", Q::Real),
        ],
        of_steps: false,
    },
    TableForm {
        id: "clearances",
        name: "ana_net_table_clearances",
        columns: &[
            NAME,
            ("ana_net_col_clearance", Q::Length),
            ("ana_net_col_least_clearance", Q::Length),
        ],
        of_steps: false,
    },
    TableForm {
        id: "exchanger_films",
        name: "ana_net_table_exchanger_films",
        columns: &[
            NAME,
            ("ana_net_col_conductance", Q::Real),
            ("ana_net_col_conductance_given", Q::Real),
        ],
        of_steps: false,
    },
    TableForm {
        id: "exchangers",
        name: "ana_net_table_exchangers",
        columns: &[NAME, ("ana_net_col_exchanged", Q::Power)],
        of_steps: false,
    },
];

const fn chart(
    id: &'static str,
    name: &'static str,
    x: (&'static str, Q),
    y: (&'static str, Q),
) -> ChartForm {
    ChartForm {
        id,
        name,
        x,
        y,
        logarithmic: [false; 2],
    }
}

/// `y` over the time.
const fn course(id: &'static str, name: &'static str, y: (&'static str, Q)) -> ChartForm {
    chart(id, name, ("ana_net_axis_time", Q::Time), y)
}

const FLOW: (&str, Q) = ("ana_net_axis_flow", Q::Real);
const RATIO: (&str, Q) = ("ana_net_axis_ratio", Q::Real);

pub(super) const CHARTS: &[ChartForm] = &[
    chart("compressor_map", "ana_net_chart_compressor", FLOW, RATIO),
    chart("turbine_map", "ana_net_chart_turbine", FLOW, RATIO),
    chart(
        "pump_curve",
        "ana_net_chart_pump",
        ("ana_net_axis_volume_flow", Q::Real),
        ("ana_net_axis_head", Q::Real),
    ),
    course(
        "pressure",
        "ana_net_chart_pressure",
        ("ana_net_axis_p", Q::Pressure),
    ),
    course(
        "temperature",
        "ana_net_chart_temperature",
        ("ana_net_axis_t", Q::Temperature),
    ),
    course(
        "metal",
        "ana_net_chart_metal",
        ("ana_net_axis_t", Q::Temperature),
    ),
    course("gap", "ana_net_chart_gap", ("ana_net_axis_gap", Q::Length)),
    course(
        "vapour",
        "ana_net_chart_vapour",
        ("ana_net_axis_part", Q::Real),
    ),
    course(
        "rod",
        "ana_net_chart_rod",
        ("ana_net_axis_place", Q::Length),
    ),
    course(
        "rod_speed",
        "ana_net_chart_rod_speed",
        ("ana_net_axis_rod_speed", Q::Velocity),
    ),
    course("flow", "ana_net_chart_flow", FLOW),
    course(
        "speed",
        "ana_net_chart_speed",
        ("ana_net_axis_n", Q::AngularVelocity),
    ),
    course("power", "ana_net_chart_power", ("ana_net_axis_w", Q::Power)),
    course(
        "margin",
        "ana_net_chart_margin",
        ("ana_net_axis_margin", Q::Real),
    ),
    course(
        "thrust",
        "ana_net_chart_thrust",
        ("ana_net_axis_f", Q::Force),
    ),
    course(
        "control",
        "ana_net_chart_control",
        ("ana_net_axis_part", Q::Real),
    ),
];
