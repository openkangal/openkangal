// SPDX-License-Identifier: AGPL-3.0-or-later
//! Holes that turn, and what the flow through a wheel pushes it with.

use super::machines::{RATIO, RUNNING, SHAFT};
use super::*;

pub(super) static HOLES: LoadForm = component(
    "net_holes",
    "Turning Holes",
    "ana_net_holes",
    &[
        FROM,
        TO,
        count("beside", "f_ana_net_holes", [10, 1, 100_000]),
        number(
            "diameter",
            "f_ana_net_diameter",
            Q::Length,
            [2.0, 1e-4, 1e6],
        ),
        number("length", "f_ana_net_length", Q::Length, [4.0, 0.0, 1e6]),
        number("rounding", "f_ana_net_rounding", Q::Length, [0.0, 0.0, 1e6]),
        number("inner", "f_ana_net_hole_from", Q::Length, [20.0, 0.0, 1e6]),
        number("outer", "f_ana_net_hole_to", Q::Length, [20.0, 0.0, 1e6]),
        number("entering", "f_ana_net_entering", Q::Real, [0.5, -5.0, 5.0]),
        SHAFT,
        RATIO,
        RUNNING,
    ],
);

pub(super) static WHEEL_FLOW: LoadForm = component(
    "net_wheel_flow",
    "Flow through a Wheel",
    "ana_net_wheel_flow",
    &[
        count("shaft", "f_ana_net_of_shaft", [1, 1, MOST]),
        FROM,
        TO,
        choice(
            "end",
            "f_ana_net_wheel_end",
            &["enters", "leaves"],
            &["ana_net_enters", "ana_net_leaves"],
        ),
        number("area", "f_ana_net_flow_area", Q::Area, [1000.0, 1e-6, 1e15]),
        // Between the flow and the axis.
        number("angle", "f_ana_net_flow_angle", Q::Angle, [0.0, 0.0, FLAT]),
    ],
);

/// Half a turn, rad.
const FLAT: f64 = std::f64::consts::PI;
