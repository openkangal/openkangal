// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cooling Item and Part by Resistances: a sink, a heat pipe, a Peltier cooler
//! or a component on a face, by its numbers instead of its drawing
//! (docs/design/cooling-items.md). A number a data sheet has to give is 0 until
//! it is typed, and the study asks for it by name.

use super::super::{always, LoadForm, Setting, Settings, Symbol, Takes};
use super::{choice, number, Q};
use crate::analysis::FacesNeeded;

const ROOM: f64 = 293.15;

fn is(s: &Settings, kind: &str) -> bool {
    s.chosen("kind") == kind
}

fn is_blown(s: &Settings) -> bool {
    is(s, "blown")
}

fn has_fins(s: &Settings) -> bool {
    is_blown(s) || is(s, "still")
}

pub(super) fn has_fan(s: &Settings) -> bool {
    is_blown(s) && s.chosen("blown_by") == "fan"
}

fn is_peltier(s: &Settings) -> bool {
    is(s, "peltier")
}

fn is_pipe(s: &Settings) -> bool {
    is(s, "pipe")
}

/// Its foot is wider than the face it stands on.
fn can_spread(s: &Settings) -> bool {
    has_fins(s) || is(s, "given")
}

fn spreads(s: &Settings) -> bool {
    can_spread(s) && s.is_on("spreads")
}

/// The foot is that of the fins, or typed.
fn foot_is_typed(s: &Settings) -> bool {
    spreads(s) && !has_fins(s)
}

const fn fin(id: &'static str, key: &'static str, usual: f64) -> Setting {
    Setting {
        when: has_fins,
        ..number(id, key, Q::Length, [usual, 1e-3, 1e4])
    }
}

const fn sheet(id: &'static str, key: &'static str, when: fn(&Settings) -> bool) -> Setting {
    Setting {
        when,
        ..number(id, key, Q::Real, [0.0, 0.0, 1e6])
    }
}

const fn count(
    id: &'static str,
    key: &'static str,
    [usual, least, most]: [u32; 3],
    when: fn(&Settings) -> bool,
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when,
    }
}

pub(super) const ITEM: &str = "cooling_item";

pub static COOLING_ITEM: LoadForm = LoadForm {
    id: ITEM,
    base: "Cooling Item",
    command: "ana_cooling_item",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "kind",
            "f_ana_cool_kind",
            &["given", "blown", "still", "pipe", "peltier"],
            &[
                "ana_cool_given",
                "ana_cool_blown",
                "ana_cool_still",
                "ana_cool_pipe",
                "ana_cool_peltier",
            ],
        ),
        number(
            "around",
            "f_ana_cool_around",
            Q::Temperature,
            [ROOM, 1.0, 5000.0],
        ),
        // K/W
        sheet("resistance", "f_ana_cool_resistance", |s| is(s, "given")),
        count("fins", "f_ana_cool_fins", [16, 2, 1000], has_fins),
        fin("height", "f_ana_cool_height", 25.0),
        fin("thickness", "f_ana_cool_thickness", 1.0),
        fin("gap", "f_ana_cool_gap", 3.0),
        fin("length", "f_ana_cool_length", 80.0),
        // W/(m·K)
        Setting {
            when: has_fins,
            ..number(
                "conducts",
                "f_ana_cool_conducts",
                Q::Real,
                [200.0, 1e-3, 1e4],
            )
        },
        Setting {
            when: is_blown,
            ..choice(
                "blown_by",
                "f_ana_cool_blown_by",
                &["flow", "fan"],
                &["ana_cool_flow", "ana_cool_fan"],
            )
        },
        // l/s
        sheet("flow", "f_ana_cool_flow", |s| is_blown(s) && !has_fan(s)),
        // Percent of the speed its curve was measured at.
        Setting {
            when: has_fan,
            ..number("turns", "f_ana_cool_turns", Q::Real, [100.0, 1.0, 500.0])
        },
        count("beside", "f_ana_cool_beside", [1, 1, 100], has_fan),
        count("behind", "f_ana_cool_behind", [1, 1, 10], has_fan),
        Setting {
            when: has_fins,
            ..number(
                "above_sea",
                "f_ana_blown_above_sea",
                Q::Real,
                [0.0, 0.0, 11_000.0],
            )
        },
        // K/W, W
        sheet("pipe", "f_ana_cool_pipe", is_pipe),
        sheet("pipe_most", "f_ana_cool_pipe_most", is_pipe),
        // A, K, V
        sheet("current", "f_ana_cool_current", is_peltier),
        Setting {
            when: is_peltier,
            ..number(
                "apart",
                "f_ana_cool_apart",
                Q::TemperatureDifference,
                [0.0, 0.0, 1000.0],
            )
        },
        sheet("amps", "f_ana_cool_amps", is_peltier),
        sheet("volts", "f_ana_cool_volts", is_peltier),
        Setting {
            when: is_peltier,
            ..number(
                "hot",
                "f_ana_cool_hot",
                Q::Temperature,
                [300.0, 1.0, 5000.0],
            )
        },
        // K/W behind a pipe or a Peltier cooler.
        sheet("beyond", "f_ana_cool_beyond", |s| {
            is_pipe(s) || is_peltier(s)
        }),
        Setting {
            id: "spreads",
            key: "f_ana_cool_spreads",
            takes: Takes::Switch(false),
            when: can_spread,
        },
        Setting {
            when: foot_is_typed,
            ..number("wide", "f_ana_cool_wide", Q::Length, [60.0, 1e-3, 1e4])
        },
        Setting {
            when: foot_is_typed,
            ..number("long", "f_ana_cool_long", Q::Length, [80.0, 1e-3, 1e4])
        },
        Setting {
            when: spreads,
            ..number("foot", "f_ana_cool_foot", Q::Length, [5.0, 1e-3, 1e4])
        },
        Setting {
            when: foot_is_typed,
            ..number(
                "foot_conducts",
                "f_ana_cool_foot_conducts",
                Q::Real,
                [200.0, 1e-3, 1e4],
            )
        },
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_heat",
};

fn open_above(s: &Settings) -> bool {
    s.is_on("open")
}

/// A component as two resistances from the inside: down to the face it stands
/// on, and up through its top to the air.
pub static PART_BY_RESISTANCES: LoadForm = LoadForm {
    id: "part_by_resistances",
    base: "Part by Resistances",
    command: "ana_part_by_resistances",
    faces: FacesNeeded::Some,
    settings: &[
        number("power", "f_ana_two_power", Q::Power, [1.0, 0.0, 1e9]),
        // K/W
        sheet("down", "f_ana_two_down", always),
        Setting {
            id: "open",
            key: "f_ana_two_open",
            takes: Takes::Switch(false),
            when: always,
        },
        sheet("up", "f_ana_two_up", open_above),
        // K/W from the top to the air.
        sheet("beyond", "f_ana_two_beyond", open_above),
        Setting {
            when: open_above,
            ..number(
                "around",
                "f_ana_cool_around",
                Q::Temperature,
                [ROOM, 1.0, 5000.0],
            )
        },
        Setting {
            id: "limited",
            key: "f_ana_two_limited",
            takes: Takes::Switch(false),
            when: always,
        },
        Setting {
            when: |s| s.is_on("limited"),
            ..number(
                "limit",
                "f_ana_two_limit",
                Q::Temperature,
                [373.15, 1.0, 5000.0],
            )
        },
    ],
    idle_without: &["power"],
    symbol: Symbol::Into,
    no_study: "err_ana_no_heat",
};
