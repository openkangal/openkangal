// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unbalance Response study: how far a shaft swings and what its bearings carry when
//! masses are off its axis, over the speed
//! (docs/design/unbalance-case.md).

use super::{always, ChartForm, LoadForm, Moves, Setting, StudyForm, Symbol, TableForm, Takes};
use super::{Settings, Watched, HOUSING_FEED, PLAIN};
use crate::analysis::bearing_feeds::BEARING_FEED;
use crate::analysis::course_feeds::COURSE_FEED;
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::LEFT_FEED;
use crate::analysis::kinds::{Family, Held, Kind, Shows};
use crate::analysis::{FacesNeeded, Restraint, SensorKind, Shown, StudyKind};
use crate::units::Quantity as Q;

const ID: &str = "unbalance";
const LOAD_ID: &str = "unbalance_mass";
const BLOW_ID: &str = "unbalance_blow";
/// How the speed goes, as `passes` says it.
const PASSES: [&str; 3] = ["standing", "even", "table"];
/// Came after files were saved.
const LATER: &[&str] = &["passes"];
/// m/s².
const PULL: f64 = 1e6;

/// Is it followed over the time?
fn passes(s: &Settings) -> bool {
    s.get("passes") != 0.0
}

fn is_shaken(s: &Settings) -> bool {
    passes(s) && s.is_on("base")
}
/// 1/min.
const FASTEST: f64 = 1e6;

const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity,
            usual,
            least,
            most,
        },
        when: always,
    }
}

/// A mass off the axis, at the middle of its faces along the shaft.
static MASS: LoadForm = LoadForm {
    id: LOAD_ID,
    base: "Unbalance",
    command: "ana_unbalance",
    faces: FacesNeeded::Some,
    settings: &[
        Setting {
            id: "given",
            key: "f_ana_unbalance_given",
            takes: Takes::Choice {
                ids: &["amount", "grade"],
                keys: &["ana_unbalance_amount", "ana_unbalance_grade"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: |s| s.get("given") == 0.0,
            ..number(
                "amount",
                "f_ana_unbalance_amount",
                Q::Real,
                [10.0, 0.0, 1e9],
            )
        },
        Setting {
            when: |s| s.get("given") == 1.0,
            ..number(
                "grade",
                "f_ana_unbalance_grade",
                Q::Real,
                [6.3, 0.0, 4000.0],
            )
        },
        number("angle", "f_ana_unbalance_angle", Q::Angle, [0.0, -7.0, 7.0]),
    ],
    idle_without: &["amount", "grade"],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_unbalance_case",
};

/// A blow across the shaft, at the middle of its faces along it; only for a
/// study over the time.
static BLOW: LoadForm = LoadForm {
    id: BLOW_ID,
    base: "Blow",
    command: "ana_rotor_blow",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "force",
            "f_ana_rotor_blow_force",
            Q::Force,
            [100.0, 0.0, 1e9],
        ),
        number(
            "angle",
            "f_ana_rotor_blow_angle",
            Q::Angle,
            [0.0, -7.0, 7.0],
        ),
        number("start", "f_ana_rotor_blow_start", Q::Time, [0.0, 0.0, 1e6]),
        number(
            "length",
            "f_ana_rotor_blow_length",
            Q::Time,
            [0.01, 1e-6, 1e3],
        ),
    ],
    idle_without: &["force"],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_unbalance_case",
};

pub static UNBALANCE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Unbalance Response",
        family: Family::Vibration,
        question: "map_ask_unbalance",
        command: "ana_case_unbalance",
        prompt: "prompt_ana_case_unbalance",
        held: Held::Must,
        restraints: Restraint::is_of_rotor,
        needs_load: Some((|l| l.is_form(LOAD_ID), "ana_missing_unbalance")),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        feeds: &[LEFT_FEED, BEARING_FEED, HOUSING_FEED, COURSE_FEED],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "running_swing")),
            SensorKind::Form(Watched::new(ID, "running_force")),
            SensorKind::Form(Watched::new(ID, "worst_speed")),
            SensorKind::Mass,
        ],
        first_sensors: 2,
        reads_density: true,
        settings: |kind| match kind {
            StudyKind::Form(f) => f.stamp_with_later(LATER),
            _ => String::new(),
        },
        ..PLAIN
    },
    settings: &[
        number(
            "running",
            "f_ana_unbalance_running",
            Q::AngularVelocity,
            [10_000.0, 1.0, FASTEST],
        ),
        number(
            "most",
            "f_ana_unbalance_most",
            Q::AngularVelocity,
            [30_000.0, 1.0, FASTEST],
        ),
        Setting {
            id: "steps",
            key: "f_ana_unbalance_steps",
            takes: Takes::Count {
                usual: 200,
                least: 10,
                most: 2000,
            },
            when: always,
        },
        number(
            "room",
            "f_ana_unbalance_room",
            Q::Length,
            [0.0, 0.0, 1000.0],
        ),
        Setting {
            id: "passes",
            key: "f_ana_unbalance_passes",
            takes: Takes::Choice {
                ids: &PASSES,
                keys: &[
                    "ana_unbalance_standing",
                    "ana_unbalance_even",
                    "ana_unbalance_table",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: |s| s.chosen("passes") == "even",
            ..number(
                "from",
                "f_ana_unbalance_from",
                Q::AngularVelocity,
                [0.0, 0.0, FASTEST],
            )
        },
        Setting {
            when: |s| s.chosen("passes") == "even",
            ..number(
                "to",
                "f_ana_unbalance_to",
                Q::AngularVelocity,
                [10_000.0, 0.0, FASTEST],
            )
        },
        Setting {
            when: |s| s.chosen("passes") == "even",
            ..number(
                "seconds",
                "f_ana_unbalance_seconds",
                Q::Time,
                [10.0, 1e-3, 1e5],
            )
        },
        Setting {
            id: "base",
            key: "f_ana_unbalance_base",
            takes: Takes::Switch(false),
            when: passes,
        },
        Setting {
            when: is_shaken,
            ..number(
                "base_pull",
                "f_ana_unbalance_base_pull",
                Q::Acceleration,
                [100.0, 0.0, PULL],
            )
        },
        Setting {
            when: is_shaken,
            ..number(
                "base_angle",
                "f_ana_unbalance_base_angle",
                Q::Angle,
                [0.0, -7.0, 7.0],
            )
        },
        Setting {
            when: is_shaken,
            ..number(
                "base_start",
                "f_ana_unbalance_base_start",
                Q::Time,
                [0.0, 0.0, 1e6],
            )
        },
        Setting {
            when: is_shaken,
            ..number(
                "base_length",
                "f_ana_unbalance_base_length",
                Q::Time,
                [0.01, 1e-6, 1e3],
            )
        },
        Setting {
            id: "base_waves",
            key: "f_ana_unbalance_base_waves",
            takes: Takes::Count {
                usual: 1,
                least: 1,
                most: 100_000,
            },
            when: is_shaken,
        },
    ],
    list: None,
    joints: false,
    loads: &[&MASS, &BLOW],
    fields: &[],
    tables: &[
        TableForm {
            id: "bearings",
            name: "f_ana_unbalance_bearings",
            columns: &[
                ("ana_rep_name", Q::Real),
                ("ana_col_running_swing", Q::Length),
                ("ana_col_running_force", Q::Force),
                ("ana_col_most_force", Q::Force),
                ("ana_col_most_at", Q::AngularVelocity),
            ],
            of_steps: false,
        },
        TableForm {
            id: "speeds",
            name: "f_ana_unbalance_shown",
            columns: &[
                ("ana_col_shown_speed", Q::AngularVelocity),
                ("ana_col_shaft_swing", Q::Length),
            ],
            of_steps: true,
        },
        TableForm {
            id: "run",
            name: "f_ana_unbalance_run_table",
            columns: &[
                ("ana_rep_name", Q::Real),
                ("ana_col_run_force", Q::Force),
                ("ana_col_most_at", Q::AngularVelocity),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "swing",
            name: "f_ana_unbalance_swing_chart",
            x: ("ana_axis_unbalance_speed", Q::AngularVelocity),
            y: ("ana_col_shaft_swing", Q::Length),
            logarithmic: [false, true],
        },
        ChartForm {
            id: "force",
            name: "f_ana_unbalance_force_chart",
            x: ("ana_axis_unbalance_speed", Q::AngularVelocity),
            y: ("ana_col_bearing_force", Q::Force),
            logarithmic: [false, true],
        },
        ChartForm {
            id: "run_swing",
            name: "f_ana_unbalance_run_swing",
            x: ("ana_axis_run_time", Q::Time),
            y: ("ana_col_shaft_swing", Q::Length),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "run_force",
            name: "f_ana_unbalance_run_force",
            x: ("ana_axis_run_time", Q::Time),
            y: ("ana_col_bearing_force", Q::Force),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "run_speed",
            name: "f_ana_unbalance_run_speed",
            x: ("ana_axis_run_time", Q::Time),
            y: ("ana_axis_unbalance_speed", Q::AngularVelocity),
            logarithmic: [false, false],
        },
    ],
    moves: Moves::Swinging,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
        told(
            "running_swing",
            "ana_running_swing",
            "Swing at Running Speed",
            Q::Length,
        ),
        told(
            "running_force",
            "ana_running_force",
            "Bearing Force",
            Q::Force,
        ),
        told("worst_swing", "ana_worst_swing", "Largest Swing", Q::Length),
        told(
            "worst_speed",
            "ana_worst_speed",
            "Speed of Largest Swing",
            Q::AngularVelocity,
        ),
        told(
            "run_swing",
            "ana_run_swing",
            "Largest Swing on the Way",
            Q::Length,
        ),
        told(
            "run_at",
            "ana_run_at",
            "Speed of Largest Swing on the Way",
            Q::AngularVelocity,
        ),
        told(
            "run_time",
            "ana_run_time",
            "Time of Largest Swing on the Way",
            Q::Time,
        ),
        told(
            "run_force",
            "ana_run_force",
            "Bearing Force on the Way",
            Q::Force,
        ),
        told("mass", "ana_rotor_mass", "Rotor Mass", Q::Mass),
    ],
    fields: &[Shown::Displacement],
    step: Some(("ana_col_shown_speed", Q::AngularVelocity)),
};

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;

    /// A file saved before the shaft could be followed over the time has its
    /// solution up to date.
    #[test]
    fn what_came_later_is_silent_until_it_is_used() {
        let usual = Filled::usual(&UNBALANCE);
        let of = |f| (UNBALANCE.kind.settings)(StudyKind::Form(f));
        assert_eq!(
            of(usual),
            "unbalance running 10000 most 30000 steps 200 room 0 "
        );
        let runs = usual.with("passes", 1.0).unwrap();
        assert!(of(runs).contains("passes 1 from 0 to 10000 seconds 10 base 0 "));
    }
}
