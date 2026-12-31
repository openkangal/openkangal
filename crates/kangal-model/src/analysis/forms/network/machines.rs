// SPDX-License-Identifier: AGPL-3.0-or-later
//! The components that turn. A machine on no shaft (number 0) runs at a
//! speed of its own.

use super::*;

/// Turns in a minute: `[usual, least, most]`.
const TURNS: [f64; 3] = [3000.0, 1e-3, 1e7];

pub(super) const SHAFT: Setting = count("shaft", "f_ana_net_on_shaft", [0, 0, MOST]);

/// The turns of the machine for one of its shaft.
pub(super) const RATIO: Setting = only(
    |s| s.count("shaft") > 0,
    number("ratio", "f_ana_net_ratio", Q::Real, [1.0, 1e-6, 1e6]),
);
pub(super) const RUNNING: Setting = only(
    |s| s.count("shaft") == 0,
    number(
        "running",
        "f_ana_net_running",
        Q::AngularVelocity,
        [3000.0, 0.0, 1e7],
    ),
);

pub(super) static PUMP: LoadForm = component(
    "net_pump",
    "Pump or Fan",
    "ana_net_pump",
    &[
        FROM,
        TO,
        choice(
            "known",
            "f_ana_net_known",
            &["point", "curve", "sized", "wheel"],
            &[
                "ana_net_known_point",
                "ana_net_known_curve",
                "ana_net_known_sized",
                "ana_net_known_wheel",
            ],
        ),
        only(
            is_sized,
            choice(
                "through",
                "f_ana_net_through",
                &["radial", "axial"],
                &["ana_net_pump_radial", "ana_net_fan_axial"],
            ),
        ),
        only(is_wheel, count("wheel", "f_ana_net_wheel", [1, 1, 99])),
        only(
            |s| !is_wheel(s),
            choice(
                "gives",
                "f_ana_net_gives",
                &["head", "pressure"],
                &["ana_net_gives_head", "ana_net_gives_pressure"],
            ),
        ),
        only(
            has_point,
            number(
                "volume_flow",
                "f_ana_net_volume_flow",
                Q::Real,
                [5.0, 1e-9, 1e9],
            ),
        ),
        only(
            |s| has_point(s) && s.chosen("gives") == "head",
            number("head", "f_ana_net_head", Q::Real, [10.0, 1e-9, 1e7]),
        ),
        only(
            |s| has_point(s) && s.chosen("gives") == "pressure",
            number("gain", "f_ana_net_gain", Q::Pressure, [0.0005, 1e-12, 1e4]),
        ),
        only(
            is_point,
            number(
                "efficiency",
                "f_ana_net_efficiency",
                Q::Real,
                [0.6, 0.01, 1.0],
            ),
        ),
        only(
            |s| !is_wheel(s) && s.chosen("gives") == "pressure",
            number(
                "density",
                "f_ana_net_curve_density",
                Q::Density,
                [1.2, 1e-3, 30_000.0],
            ),
        ),
        number("speed", "f_ana_net_curve_speed", Q::AngularVelocity, TURNS),
        only(
            |s| is_wheel(s) || is_sized(s),
            number(
                "clearance",
                "f_ana_net_wheel_gap",
                Q::Length,
                [0.2, 0.0, 50.0],
            ),
        ),
        only(
            |s| is_wheel(s) || is_sized(s) && s.chosen("through") == "radial",
            number(
                "roughness",
                "f_ana_net_wheel_roughness",
                Q::Length,
                [0.01, 0.0, 5.0],
            ),
        ),
        SHAFT,
        RATIO,
        RUNNING,
    ],
);

fn is_sized(s: &Settings) -> bool {
    s.chosen("known") == "sized"
}

/// Is its point of duty typed?
fn has_point(s: &Settings) -> bool {
    is_point(s) || is_sized(s)
}

fn is_point(s: &Settings) -> bool {
    s.chosen("known") == "point"
}

pub(super) static COMPRESSOR: LoadForm = component(
    "net_compressor",
    "Compressor",
    "ana_net_compressor",
    &[
        FROM,
        TO,
        choice(
            "known",
            "f_ana_net_known",
            &["point", "map", "wheel"],
            &[
                "ana_net_known_point",
                "ana_net_known_map",
                "ana_net_known_wheel",
            ],
        ),
        only(is_wheel, count("wheel", "f_ana_net_wheel", [1, 1, 99])),
        only(is_wheel, count("vanes", "f_ana_net_diffuser", [0, 0, 99])),
        only(
            is_point,
            number("flow", "f_ana_net_flow_rated", Q::Real, [0.1, 1e-6, 1e5]),
        ),
        only(
            is_point,
            number(
                "pressure_ratio",
                "f_ana_net_pressure_ratio",
                Q::Real,
                [2.0, 1.01, 12.0],
            ),
        ),
        only(is_not_map, speed_rated()),
        number("made_p", "f_ana_net_made_p", Q::Pressure, AIR),
        number(
            "made_t",
            "f_ana_net_made_t",
            Q::Temperature,
            [288.15, 100.0, 4000.0],
        ),
        SHAFT,
        RATIO,
        RUNNING,
    ],
);

pub(super) static TURBINE: LoadForm = component(
    "net_turbine",
    "Turbine",
    "ana_net_turbine",
    &[
        FROM,
        TO,
        choice(
            "known",
            "f_ana_net_known",
            &["point", "map", "wheel"],
            &[
                "ana_net_known_point",
                "ana_net_known_map",
                "ana_net_known_wheel",
            ],
        ),
        only(is_wheel, count("wheel", "f_ana_net_wheel", [1, 1, 99])),
        only(is_wheel, count("vanes", "f_ana_net_vanes", [0, 0, 99])),
        only(
            is_point,
            choice(
                "through",
                "f_ana_net_through",
                &["axial", "radial"],
                &["ana_net_axial", "ana_net_radial"],
            ),
        ),
        only(
            is_point,
            number("flow", "f_ana_net_flow_rated", Q::Real, [0.1, 1e-6, 1e5]),
        ),
        only(
            is_point,
            number(
                "pressure_ratio",
                "f_ana_net_expansion",
                Q::Real,
                [1.8, 1.01, 8.0],
            ),
        ),
        only(is_not_map, speed_rated()),
        number("made_p", "f_ana_net_made_p", Q::Pressure, [0.2, 1e-6, 1e4]),
        number(
            "made_t",
            "f_ana_net_made_t",
            Q::Temperature,
            [900.0, 100.0, 4000.0],
        ),
        SHAFT,
        RATIO,
        RUNNING,
    ],
);

const fn speed_rated() -> Setting {
    number(
        "speed",
        "f_ana_net_speed_rated",
        Q::AngularVelocity,
        [60_000.0, 1e-3, 1e7],
    )
}

fn is_wheel(s: &Settings) -> bool {
    s.chosen("known") == "wheel"
}

fn is_not_map(s: &Settings) -> bool {
    s.chosen("known") != "map"
}

pub(super) static DISC_ROOM: LoadForm = component(
    "net_disc_room",
    "Room beside a Disc",
    "ana_net_disc_room",
    &[
        count("from", "f_ana_net_inner_point", [1, 1, MOST]),
        count("to", "f_ana_net_outer_point", [2, 1, MOST]),
        number("inner", "f_ana_net_inner", Q::Length, [10.0, 0.0, 1e6]),
        number("outer", "f_ana_net_outer", Q::Length, [60.0, 1e-4, 1e6]),
        number("gap", "f_ana_net_room_gap", Q::Length, [2.0, 1e-4, 1e5]),
        number("entering", "f_ana_net_entering", Q::Real, [0.43, -5.0, 5.0]),
        switch("both", "f_ana_net_both_turn", false),
        SIDE,
        SHAFT,
        RATIO,
        RUNNING,
    ],
);

const SIDE: Setting = choice(
    "side",
    "f_ana_net_side",
    &["along", "against"],
    &["ana_net_along", "ana_net_against"],
);

pub(super) static FACE: LoadForm = component(
    "net_face",
    "Face under Pressure",
    "ana_net_face",
    &[
        count("shaft", "f_ana_net_of_shaft", [1, 1, MOST]),
        count("from", "f_ana_net_inner_point", [1, 1, MOST]),
        count("to", "f_ana_net_outer_point", [1, 1, MOST]),
        number("inner", "f_ana_net_inner", Q::Length, [0.0, 0.0, 1e6]),
        number("outer", "f_ana_net_outer", Q::Length, [60.0, 1e-4, 1e6]),
        SIDE,
    ],
);
