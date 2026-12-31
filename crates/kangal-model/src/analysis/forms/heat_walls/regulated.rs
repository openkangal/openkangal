// SPDX-License-Identifier: AGPL-3.0-or-later
//! Regulated Heat: a heater, a cooler or a fan that follows a temperature felt
//! somewhere: on and off between two, less and less towards one, or by a table.

use super::super::{LoadForm, Setting, Settings, Symbol, Takes};
use super::{choice, number, Q};
use crate::analysis::FacesNeeded;

fn is_film(s: &Settings) -> bool {
    s.chosen("acts") == "film"
}

fn makes_heat(s: &Settings) -> bool {
    !is_film(s)
}

fn is_switch(s: &Settings) -> bool {
    s.chosen("way") == "switch"
}

fn is_band(s: &Settings) -> bool {
    s.chosen("way") == "band"
}

pub(super) fn has_table(s: &Settings) -> bool {
    s.chosen("way") == "table"
}

fn at_a_place(s: &Settings) -> bool {
    s.chosen("feels") == "point"
}

pub(super) const ID: &str = "regulated_heat";

const fn place(id: &'static str, key: &'static str) -> Setting {
    Setting {
        when: at_a_place,
        ..number(id, key, Q::Length, [0.0, -1e6, 1e6])
    }
}

pub static REGULATED_HEAT: LoadForm = LoadForm {
    id: ID,
    base: "Regulated Heat",
    command: "ana_regulated_heat",
    faces: FacesNeeded::Bodies,
    settings: &[
        choice(
            "acts",
            "f_ana_reg_acts",
            &["bodies", "faces", "film"],
            &["ana_reg_bodies", "ana_reg_faces", "ana_reg_film"],
        ),
        Setting {
            when: makes_heat,
            ..number("power", "f_ana_reg_power", Q::Power, [100.0, -1e9, 1e9])
        },
        Setting {
            when: is_film,
            ..number("film", "f_ana_reg_film", Q::HeatTransfer, [50.0, 0.0, 1e7])
        },
        Setting {
            when: is_film,
            ..number(
                "around",
                "f_ana_turn_around",
                Q::Temperature,
                [293.15, 1.0, 5000.0],
            )
        },
        choice(
            "way",
            "f_ana_reg_way",
            &["switch", "band", "table"],
            &["ana_reg_switch", "ana_reg_band", "ana_reg_table"],
        ),
        Setting {
            when: is_switch,
            ..number(
                "low",
                "f_ana_reg_low",
                Q::Temperature,
                [331.15, 1.0, 5000.0],
            )
        },
        Setting {
            when: is_switch,
            ..number(
                "high",
                "f_ana_reg_high",
                Q::Temperature,
                [335.15, 1.0, 5000.0],
            )
        },
        // Nothing at this temperature, all of it a band away.
        Setting {
            when: is_band,
            ..number(
                "goal",
                "f_ana_reg_goal",
                Q::Temperature,
                [333.15, 1.0, 5000.0],
            )
        },
        Setting {
            when: is_band,
            ..number(
                "width",
                "f_ana_reg_width",
                Q::TemperatureDifference,
                [10.0, 1e-3, 5000.0],
            )
        },
        Setting {
            id: "cools",
            key: "f_ana_reg_cools",
            takes: Takes::Switch(false),
            when: |s| !has_table(s),
        },
        choice(
            "feels",
            "f_ana_reg_feels",
            &["warmest", "faces", "point", "itself"],
            &[
                "ana_reg_warmest",
                "ana_reg_at_faces",
                "ana_reg_point",
                "ana_reg_itself",
            ],
        ),
        place("at_x", "f_ana_reg_at_x"),
        place("at_y", "f_ana_reg_at_y"),
        place("at_z", "f_ana_reg_at_z"),
        Setting {
            when: is_switch,
            ..number("lag", "f_ana_reg_lag", Q::Time, [0.0, 0.0, 1e6])
        },
        Setting {
            when: is_switch,
            ..number("wait", "f_ana_reg_wait", Q::Time, [0.0, 0.0, 1e6])
        },
    ],
    idle_without: &["power", "film"],
    symbol: Symbol::Into,
    no_study: "err_ana_no_heat",
};
