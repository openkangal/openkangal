// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal that holds heat, and the ways heat takes to it.

use super::*;

/// The number of a body; 0: none.
pub(super) const fn body(id: &'static str, key: &'static str) -> Setting {
    count(id, key, [0, 0, MOST])
}

pub(super) static METAL: LoadForm = component(
    "net_metal",
    "Metal Part",
    "ana_net_metal",
    &[
        count("number", "f_ana_net_metal_number", [1, 1, MOST]),
        number("mass", "f_ana_net_mass", Q::Mass, [0.1, 1e-9, 1e9]),
        choice(
            "capacity",
            "f_ana_net_capacity",
            &["even", "table"],
            &["ana_net_capacity_even", "ana_net_capacity_table"],
        ),
        only(
            |s| s.chosen("capacity") == "even",
            number("cp", "f_ana_net_cp", Q::Real, [460.0, 1.0, 50_000.0]),
        ),
        number(
            "temperature",
            "f_ana_net_temperature_start",
            Q::Temperature,
            WARM,
        ),
        number("made", "f_ana_net_made", Q::Power, [0.0, -1e12, 1e12]),
    ],
);

fn with(s: &Settings, what: &str) -> bool {
    s.chosen("with") == what
}

fn film(s: &Settings, what: &str) -> bool {
    with(s, "stream") && s.chosen("film") == what
}

pub(super) static HEAT_PATH: LoadForm = component(
    "net_heat_path",
    "Heat Path",
    "ana_net_heat_path",
    &[
        count("metal", "f_ana_net_metal", [1, 1, MOST]),
        choice(
            "with",
            "f_ana_net_with",
            &["stream", "metal", "outside", "point"],
            &[
                "ana_net_with_stream",
                "ana_net_with_metal",
                "ana_net_with_outside",
                "ana_net_with_point",
            ],
        ),
        only(|s| with(s, "stream"), FROM),
        only(|s| with(s, "stream"), TO),
        only(
            |s| with(s, "metal"),
            count("other", "f_ana_net_other_metal", [2, 1, MOST]),
        ),
        only(|s| with(s, "point"), POINT),
        only(
            |s| with(s, "stream"),
            choice(
                "film",
                "f_ana_net_film",
                &["flow", "even", "channel", "disc", "opposite"],
                &[
                    "ana_net_film_flow",
                    "ana_net_film_even",
                    "ana_net_film_channel",
                    "ana_net_film_disc",
                    "ana_net_film_opposite",
                ],
            ),
        ),
        only(
            |s| ["flow", "even", "channel"].iter().any(|f| film(s, f)),
            number("area", "f_ana_net_area", Q::Area, [10_000.0, 1e-6, 1e15]),
        ),
        only(
            |s| film(s, "flow") || film(s, "even"),
            number(
                "transfer",
                "f_ana_net_film_transfer",
                Q::HeatTransfer,
                [100.0, 0.0, 1e7],
            ),
        ),
        only(
            |s| film(s, "flow"),
            number("known_at", "f_ana_net_known_at", Q::Real, [0.1, 1e-9, 1e9]),
        ),
        only(
            |s| film(s, "flow"),
            number("power", "f_ana_net_flow_power", Q::Real, [0.8, 0.0, 2.0]),
        ),
        only(
            |s| !with(s, "stream"),
            number(
                "conductance",
                "f_ana_net_path_conductance",
                Q::Real,
                [1.0, 0.0, 1e12],
            ),
        ),
        only(
            |s| with(s, "metal") || with(s, "outside"),
            number("shines", "f_ana_net_shines", Q::Area, [0.0, 0.0, 1e15]),
        ),
        only(|s| with(s, "outside"), OVER_TIME),
        only(
            |s| with(s, "outside") && !s.is_on("over_time"),
            number("outside", "f_ana_net_outside", Q::Temperature, WARM),
        ),
    ],
);
