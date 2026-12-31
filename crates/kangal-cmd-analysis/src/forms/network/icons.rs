// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of Flow Network and its components: the signs of flow diagrams
//! where there are such.

use super::icons_plant as plant;
use crate::registry::icon::{Icon, Ink::*, Stroke};

pub(super) const ICONS: &[Icon] = &[
    ("ana_case_network", CASE),
    ("ana_net_open_end", OPEN_END),
    ("ana_net_pipe", PIPE),
    ("ana_net_fitting", FITTING),
    ("ana_net_valve", VALVE),
    ("ana_net_nozzle", NOZZLE),
    ("ana_net_seal", SEAL),
    ("ana_net_tank", TANK),
    ("ana_net_source", SOURCE),
    ("ana_net_heater", HEATER),
    ("ana_net_exchanger", EXCHANGER),
    ("ana_net_pump", PUMP),
    ("ana_net_compressor", COMPRESSOR),
    ("ana_net_turbine", TURBINE),
    ("ana_net_shaft", SHAFT),
    ("ana_net_motor", MOTOR),
    ("ana_net_controller", CONTROLLER),
    ("ana_net_disc_room", DISC_ROOM),
    ("ana_net_face", FACE),
    ("ana_net_other_fluid", OTHER_FLUID),
    ("ana_net_metal", METAL),
    ("ana_net_heat_path", HEAT_PATH),
    ("ana_net_holes", HOLES),
    ("ana_net_wheel_flow", WHEEL_FLOW),
    ("ana_net_displacer", plant::DISPLACER),
    ("ana_net_expander", plant::EXPANDER),
    ("ana_net_cylinder", plant::CYLINDER),
    ("ana_net_four_way", plant::FOUR_WAY),
    ("ana_net_oil_pump", plant::OIL_PUMP),
    ("ana_net_flow_valve", plant::FLOW_VALVE),
];

/// A circuit with a pump and a tank.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.36, 0.3), (0.8, 0.3), (0.8, 0.5)]),
    Stroke::Line(Plain, &[(0.24, 0.42), (0.24, 0.78), (0.66, 0.78)]),
    Stroke::Circle(Accent, (0.24, 0.3), 0.13),
    Stroke::Line(Accent, &[(0.18, 0.23), (0.36, 0.3), (0.18, 0.37)]),
    Stroke::Closed(Plain, &[(0.66, 0.5), (0.94, 0.5), (0.94, 0.9), (0.66, 0.9)]),
    Stroke::Line(Accent, &[(0.66, 0.64), (0.94, 0.64)]),
];

const OPEN_END: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.1, 0.36), (0.6, 0.36)]),
    Stroke::Line(Plain, &[(0.1, 0.64), (0.6, 0.64)]),
    Stroke::Arrow(Accent, (0.4, 0.5), (0.92, 0.5)),
];

const PIPE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.36), (0.92, 0.36)]),
    Stroke::Line(Plain, &[(0.08, 0.64), (0.92, 0.64)]),
    Stroke::Arrow(Accent, (0.24, 0.5), (0.78, 0.5)),
];

const FITTING: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[(0.08, 0.22), (0.6, 0.22), (0.78, 0.4), (0.78, 0.92)],
    ),
    Stroke::Line(Plain, &[(0.08, 0.5), (0.44, 0.5), (0.5, 0.56), (0.5, 0.92)]),
    Stroke::Arrow(Accent, (0.64, 0.5), (0.64, 0.86)),
];

const VALVE: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.12, 0.4), (0.5, 0.6), (0.12, 0.8)]),
    Stroke::Closed(Plain, &[(0.88, 0.4), (0.5, 0.6), (0.88, 0.8)]),
    Stroke::Line(Accent, &[(0.5, 0.6), (0.5, 0.24)]),
    Stroke::Line(Accent, &[(0.32, 0.24), (0.68, 0.24)]),
];

const NOZZLE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.1, 0.24), (0.3, 0.24), (0.58, 0.42)]),
    Stroke::Line(Plain, &[(0.1, 0.76), (0.3, 0.76), (0.58, 0.58)]),
    Stroke::Arrow(Accent, (0.4, 0.5), (0.94, 0.5)),
];

/// Teeth over a shaft.
const SEAL: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.7), (0.92, 0.7)]),
    Stroke::Line(Plain, &[(0.08, 0.2), (0.92, 0.2)]),
    Stroke::Line(Accent, &[(0.2, 0.2), (0.26, 0.62), (0.32, 0.2)]),
    Stroke::Line(Accent, &[(0.44, 0.2), (0.5, 0.62), (0.56, 0.2)]),
    Stroke::Line(Accent, &[(0.68, 0.2), (0.74, 0.62), (0.8, 0.2)]),
];

const TANK: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.2, 0.14), (0.2, 0.84), (0.8, 0.84), (0.8, 0.14)]),
    Stroke::Line(Accent, &[(0.2, 0.42), (0.8, 0.42)]),
    Stroke::Line(Accent, &[(0.42, 0.52), (0.58, 0.52)]),
];

const SOURCE: &[Stroke] = &[
    Stroke::Circle(Plain, (0.66, 0.5), 0.24),
    Stroke::Arrow(Accent, (0.06, 0.5), (0.66, 0.5)),
];

const HEATER: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.2), (0.92, 0.2)]),
    Stroke::Line(Plain, &[(0.08, 0.44), (0.92, 0.44)]),
    Stroke::Closed(
        Accent,
        &[
            (0.5, 0.52),
            (0.66, 0.72),
            (0.6, 0.88),
            (0.4, 0.88),
            (0.34, 0.72),
        ],
    ),
];

const EXCHANGER: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.34),
    Stroke::Line(
        Accent,
        &[
            (0.04, 0.5),
            (0.3, 0.5),
            (0.42, 0.32),
            (0.58, 0.68),
            (0.7, 0.5),
            (0.96, 0.5),
        ],
    ),
];

const PUMP: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.34),
    Stroke::Line(Accent, &[(0.36, 0.2), (0.84, 0.5), (0.36, 0.8)]),
];

const COMPRESSOR: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.18, 0.14), (0.82, 0.34), (0.82, 0.66), (0.18, 0.86)],
    ),
    Stroke::Arrow(Accent, (0.28, 0.5), (0.74, 0.5)),
];

const TURBINE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.18, 0.34), (0.82, 0.14), (0.82, 0.86), (0.18, 0.66)],
    ),
    Stroke::Arrow(Accent, (0.28, 0.5), (0.74, 0.5)),
];

const SHAFT: &[Stroke] = &[
    Stroke::Line(Accent, &[(0.06, 0.5), (0.94, 0.5)]),
    Stroke::Closed(
        Plain,
        &[(0.24, 0.18), (0.36, 0.18), (0.36, 0.82), (0.24, 0.82)],
    ),
    Stroke::Closed(
        Plain,
        &[(0.64, 0.28), (0.76, 0.28), (0.76, 0.72), (0.64, 0.72)],
    ),
];

const MOTOR: &[Stroke] = &[
    Stroke::Circle(Plain, (0.42, 0.5), 0.32),
    Stroke::Line(
        Accent,
        &[
            (0.28, 0.64),
            (0.28, 0.36),
            (0.42, 0.54),
            (0.56, 0.36),
            (0.56, 0.64),
        ],
    ),
    Stroke::Line(Plain, &[(0.74, 0.5), (0.96, 0.5)]),
];

/// A dial with its hand.
const CONTROLLER: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.42), 0.3),
    Stroke::Line(Accent, &[(0.5, 0.42), (0.68, 0.24)]),
    Stroke::Line(Accent, &[(0.5, 0.72), (0.5, 0.94)]),
];

const DISC_ROOM: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.24, 0.12), (0.4, 0.12), (0.4, 0.88), (0.24, 0.88)],
    ),
    Stroke::Line(Plain, &[(0.74, 0.12), (0.74, 0.88)]),
    Stroke::Arrow(Accent, (0.57, 0.8), (0.57, 0.24)),
];

const FACE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.6, 0.12), (0.76, 0.12), (0.76, 0.88), (0.6, 0.88)],
    ),
    Stroke::Arrow(Accent, (0.14, 0.28), (0.58, 0.28)),
    Stroke::Arrow(Accent, (0.14, 0.5), (0.58, 0.5)),
    Stroke::Arrow(Accent, (0.14, 0.72), (0.58, 0.72)),
];

/// A drop.
const OTHER_FLUID: &[Stroke] = &[
    Stroke::Closed(
        Accent,
        &[
            (0.5, 0.1),
            (0.72, 0.46),
            (0.76, 0.64),
            (0.66, 0.82),
            (0.5, 0.88),
            (0.34, 0.82),
            (0.24, 0.64),
            (0.28, 0.46),
        ],
    ),
    Stroke::Line(Plain, &[(0.38, 0.66), (0.46, 0.76)]),
];

/// A block with a thermometer.
const METAL: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.12, 0.3), (0.6, 0.3), (0.6, 0.86), (0.12, 0.86)]),
    Stroke::Line(Accent, &[(0.8, 0.14), (0.8, 0.66)]),
    Stroke::Circle(Accent, (0.8, 0.76), 0.1),
];

/// Heat from a block to a stream.
const HEAT_PATH: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.1, 0.2), (0.36, 0.2), (0.36, 0.8), (0.1, 0.8)]),
    Stroke::Line(Plain, &[(0.84, 0.14), (0.84, 0.86)]),
    Stroke::Arrow(Accent, (0.4, 0.36), (0.8, 0.36)),
    Stroke::Arrow(Accent, (0.4, 0.64), (0.8, 0.64)),
];

/// A disc with holes around its axis.
const HOLES: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.4),
    Stroke::Circle(Accent, (0.5, 0.24), 0.08),
    Stroke::Circle(Accent, (0.73, 0.63), 0.08),
    Stroke::Circle(Accent, (0.27, 0.63), 0.08),
];

/// A wheel with the flow into it along its axis.
const WHEEL_FLOW: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.44, 0.36), (0.8, 0.1), (0.8, 0.9), (0.44, 0.64)]),
    Stroke::Arrow(Accent, (0.06, 0.5), (0.4, 0.5)),
];
