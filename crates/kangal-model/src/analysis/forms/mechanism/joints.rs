// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is asked for each joint of a mechanism: how it is driven, what rubs
//! in it, its spring and how it starts.

use super::{always, number, Q};
use crate::analysis::forms::{ListForm, Setting, Settings, Takes};

pub(super) const JOINTS: ListForm = ListForm {
    key: "f_ana_mec_joints",
    settings: SETTINGS,
};

/// How a joint moves, in the order of [`Takes::Choice`].
const WAYS: &[&str] = &["command", "even", "goes", "pushed", "free"];

fn is(s: &Settings, way: &str) -> bool {
    s.chosen("moves") == way
}

/// Can it start with a speed of its own?
fn starts(s: &Settings) -> bool {
    !is(s, "even") && !is(s, "goes")
}

/// Does the size of its pin count?
fn has_pin(s: &Settings) -> bool {
    ["coefficient", "play", "wear"]
        .iter()
        .any(|id| s.get(id) > 0.0)
}

const fn when(of: Setting, when: fn(&Settings) -> bool) -> Setting {
    Setting { when, ..of }
}

const MOST: f64 = 1e12;

const SETTINGS: &[Setting] = &[
    Setting {
        id: "moves",
        key: "f_ana_mec_moves",
        takes: Takes::Choice {
            ids: WAYS,
            keys: &[
                "ana_mec_by_command",
                "ana_mec_even",
                "ana_mec_goes",
                "ana_mec_pushed",
                "ana_mec_free",
            ],
            usual: 0,
        },
        when: always,
    },
    when(
        number(
            "turn_speed",
            "f_ana_mec_turn_speed",
            Q::AngularVelocity,
            [60.0, -1e7, 1e7],
        ),
        |s| is(s, "even"),
    ),
    when(
        number(
            "slide_speed",
            "f_ana_mec_slide_speed",
            Q::Velocity,
            [100.0, -1e7, 1e7],
        ),
        |s| is(s, "even"),
    ),
    when(
        number("turn_by", "f_ana_mec_turn_by", Q::Angle, [1.0, -1e4, 1e4]),
        |s| is(s, "goes"),
    ),
    when(
        number(
            "slide_by",
            "f_ana_mec_slide_by",
            Q::Length,
            [10.0, -1e6, 1e6],
        ),
        |s| is(s, "goes"),
    ),
    when(
        number("within", "f_ana_mec_within", Q::Time, [1.0, 1e-6, 1e6]),
        |s| is(s, "goes"),
    ),
    when(
        number("torque", "f_ana_mec_torque", Q::Moment, [1.0, -MOST, MOST]),
        |s| is(s, "pushed"),
    ),
    when(
        number("force", "f_ana_mec_force", Q::Force, [1.0, -MOST, MOST]),
        |s| is(s, "pushed"),
    ),
    when(
        number(
            "idle_turn",
            "f_ana_mec_idle_turn",
            Q::AngularVelocity,
            [0.0, 0.0, 1e7],
        ),
        |s| is(s, "pushed"),
    ),
    when(
        number(
            "idle_slide",
            "f_ana_mec_idle_slide",
            Q::Velocity,
            [0.0, 0.0, 1e7],
        ),
        |s| is(s, "pushed"),
    ),
    number(
        "coefficient",
        "f_ana_mec_friction",
        Q::Real,
        [0.0, 0.0, 10.0],
    ),
    when(
        number("radius", "f_ana_mec_radius", Q::Length, [0.0, 0.0, 1e6]),
        has_pin,
    ),
    when(
        number("length", "f_ana_mec_length", Q::Length, [0.0, 0.0, 1e6]),
        has_pin,
    ),
    number(
        "damping_turn",
        "f_ana_mec_damping_turn",
        Q::Real,
        [0.0, 0.0, MOST],
    ),
    number(
        "damping_slide",
        "f_ana_mec_damping_slide",
        Q::Real,
        [0.0, 0.0, MOST],
    ),
    number(
        "spring_turn",
        "f_ana_mec_spring_turn",
        Q::Real,
        [0.0, 0.0, MOST],
    ),
    number(
        "spring_slide",
        "f_ana_mec_spring_slide",
        Q::Real,
        [0.0, 0.0, MOST],
    ),
    when(
        number(
            "start_turn",
            "f_ana_mec_start_turn",
            Q::AngularVelocity,
            [0.0, -1e7, 1e7],
        ),
        starts,
    ),
    when(
        number(
            "start_slide",
            "f_ana_mec_start_slide",
            Q::Velocity,
            [0.0, -1e7, 1e7],
        ),
        starts,
    ),
    when(
        number("bounce", "f_ana_mec_bounce", Q::Real, [0.3, 0.0, 1.0]),
        starts,
    ),
    number("play", "f_ana_mec_play", Q::Length, [0.0, 0.0, 100.0]),
    when(
        number(
            "play_stiffness",
            "f_ana_mec_play_stiffness",
            Q::Real,
            [1e4, 1e-3, MOST],
        ),
        |s| s.get("play") > 0.0,
    ),
    when(
        number(
            "play_bounce",
            "f_ana_mec_play_bounce",
            Q::Real,
            [0.8, 0.0, 1.0],
        ),
        |s| s.get("play") > 0.0,
    ),
    number("wear", "f_ana_mec_wear", Q::Real, [0.0, 0.0, 1e9]),
];
