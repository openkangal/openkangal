// SPDX-License-Identifier: AGPL-3.0-or-later
//! What turns the machines and what steers the network.

use super::*;

pub(super) static SHAFT: LoadForm = component(
    "net_shaft",
    "Shaft",
    "ana_net_shaft",
    &[
        count("number", "f_ana_net_shaft_number", [1, 1, MOST]),
        choice(
            "turns",
            "f_ana_net_turns",
            &["freely", "held", "course"],
            &["ana_net_freely", "ana_net_held", "ana_net_course"],
        ),
        only(
            |s| s.chosen("turns") != "course",
            number(
                "speed",
                "f_ana_net_shaft_speed",
                Q::AngularVelocity,
                [3000.0, 0.0, 1e7],
            ),
        ),
        only(
            |s| s.chosen("turns") == "freely",
            number(
                "inertia",
                "f_ana_net_inertia",
                Q::Inertia,
                [100.0, 1e-6, 1e15],
            ),
        ),
        number("friction", "f_ana_net_friction", Q::Moment, [0.0, 0.0, 1e9]),
        number("drag", "f_ana_net_drag", Q::Real, [0.0, 0.0, 1e9]),
        number("passed", "f_ana_net_passed", Q::Real, [1.0, 0.01, 1.0]),
    ],
);

pub(super) static MOTOR: LoadForm = component(
    "net_motor",
    "Motor or Brake",
    "ana_net_motor",
    &[
        count("shaft", "f_ana_net_of_shaft", [1, 1, MOST]),
        choice(
            "does",
            "f_ana_net_does",
            &["drives", "brakes"],
            &["ana_net_drives", "ana_net_brakes"],
        ),
        choice(
            "torque_by",
            "f_ana_net_torque_by",
            &["even", "falling", "power", "square"],
            &[
                "ana_net_torque_even",
                "ana_net_torque_falling",
                "ana_net_torque_power",
                "ana_net_torque_square",
            ],
        ),
        only(
            |s| s.chosen("torque_by") != "power",
            number("torque", "f_ana_net_torque", Q::Moment, [1.0, 0.0, 1e9]),
        ),
        only(
            |s| s.chosen("torque_by") == "power",
            number(
                "power",
                "f_ana_net_motor_power",
                Q::Power,
                [100.0, 0.0, 1e12],
            ),
        ),
        only(
            |s| s.chosen("torque_by") != "even",
            number(
                "speed",
                "f_ana_net_motor_speed",
                Q::AngularVelocity,
                [3000.0, 1e-3, 1e7],
            ),
        ),
        OVER_TIME,
        super::CONTROLLER,
    ],
);

/// What a controller senses.
fn senses(s: &Settings, what: &str) -> bool {
    s.chosen("senses") == what
}

fn is_still(s: &Settings, what: &str) -> bool {
    senses(s, what) && !s.is_on("over_time")
}

pub(super) static CONTROLLER: LoadForm = component(
    "net_controller",
    "Controller",
    "ana_net_controller",
    &[
        count("number", "f_ana_net_controller_number", [1, 1, MOST]),
        choice(
            "senses",
            "f_ana_net_senses",
            &["temperature", "pressure", "flow", "speed", "above_boiling"],
            &[
                "ana_net_sense_temperature",
                "ana_net_sense_pressure",
                "ana_net_sense_flow",
                "ana_net_sense_speed",
                "ana_net_sense_above",
            ],
        ),
        only(
            |s| !senses(s, "speed"),
            count("point", "f_ana_net_sensed_point", [1, 1, MOST]),
        ),
        only(
            |s| senses(s, "flow"),
            count("to", "f_ana_net_to", [2, 1, MOST]),
        ),
        only(
            |s| senses(s, "speed"),
            count("shaft", "f_ana_net_of_shaft", [1, 1, MOST]),
        ),
        OVER_TIME,
        only(
            |s| is_still(s, "temperature"),
            number(
                "temperature",
                "f_ana_net_wanted_temperature",
                Q::Temperature,
                [333.15, 1.0, 4000.0],
            ),
        ),
        only(
            |s| is_still(s, "pressure"),
            number(
                "pressure",
                "f_ana_net_wanted_pressure",
                Q::Pressure,
                [0.2, 1e-6, 1e4],
            ),
        ),
        only(
            |s| is_still(s, "flow"),
            number("flow", "f_ana_net_wanted_flow", Q::Real, [0.1, -1e9, 1e9]),
        ),
        only(
            |s| is_still(s, "speed"),
            number(
                "speed",
                "f_ana_net_wanted_speed",
                Q::AngularVelocity,
                [3000.0, 0.0, 1e7],
            ),
        ),
        only(
            |s| is_still(s, "above_boiling"),
            number(
                "above",
                "f_ana_net_wanted_above",
                Q::TemperatureDifference,
                [5.0, -500.0, 500.0],
            ),
        ),
        choice(
            "acts",
            "f_ana_net_control_acts",
            &["when_low", "when_high"],
            &["ana_net_when_low", "ana_net_when_high"],
        ),
        number("band", "f_ana_net_band", Q::Real, [10.0, 1e-9, 1e9]),
        switch("resets", "f_ana_net_resets", true),
        only(
            |s| s.is_on("resets"),
            number("reset", "f_ana_net_reset", Q::Time, [10.0, 1e-6, 1e8]),
        ),
        only(
            |s| s.is_on("resets"),
            number("start", "f_ana_net_output", Q::Real, [0.5, 0.0, 1.0]),
        ),
    ],
);
