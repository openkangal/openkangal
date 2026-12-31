// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mechanism study: a mechanism of the product in motion, what its drives
//! need and what its joints carry over the time (docs/design/motion.md).

mod gives;
mod joints;
pub(super) mod passed_on;
pub(super) mod table_force;

use super::condensed::{CONDENSED_FEED, SECOND_FEED, THIRD_FEED};
use super::{always, LoadForm, Moves, Setting, StudyForm, Symbol, Takes, Watched, PLAIN};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, Load, SensorKind, StudyKind};
use crate::units::Quantity as Q;
use passed_on::{BELT, CAM, TEETH};
use table_force::TABLE_FORCE;

pub const MECHANISM_ID: &str = "mechanism";
/// Came after files were saved.
const LATER: &[&str] = &["rest"];

/// Two parts that may touch, by faces of both.
pub static CONTACT: LoadForm = LoadForm {
    id: "mechanism_contact",
    base: "Contact of Parts",
    command: "ana_mechanism_contact",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "stiffness",
            "f_ana_mec_contact_stiffness",
            Q::Stiffness,
            [1000.0, 1e-6, 1e9],
        ),
        number(
            "bounce",
            "f_ana_mec_contact_bounce",
            Q::Real,
            [0.3, 0.0, 1.0],
        ),
        number(
            "friction",
            "f_ana_mec_contact_friction",
            Q::Real,
            [0.1, 0.0, 10.0],
        ),
        number(
            "tile",
            "f_ana_mec_contact_tile",
            Q::Length,
            [2.0, 1e-3, 1e4],
        ),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_mechanism_case",
};

/// A spring with a damper between two parts, by a face of each.
pub static SPRING: LoadForm = LoadForm {
    id: "mechanism_spring",
    base: "Spring between Parts",
    command: "ana_mechanism_spring",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "stiffness",
            "f_ana_mec_spring_stiffness",
            Q::Real,
            [1.0, 0.0, 1e12],
        ),
        number(
            "damping",
            "f_ana_mec_spring_damping",
            Q::Real,
            [0.0, 0.0, 1e12],
        ),
        number(
            "pull",
            "f_ana_mec_spring_pull",
            Q::Force,
            [0.0, -1e12, 1e12],
        ),
    ],
    idle_without: &["stiffness", "damping", "pull"],
    symbol: Symbol::None,
    no_study: "err_ana_no_mechanism_case",
};

/// A number that is always asked for: `[usual, least, most]`.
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

const fn count(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

pub static MECHANISM: StudyForm = StudyForm {
    id: MECHANISM_ID,
    kind: Kind {
        base: "Mechanism",
        family: Family::Vibration,
        question: "map_ask_mechanism",
        command: "ana_case_mechanism",
        prompt: "prompt_ana_case_mechanism",
        basis: Basis::Own,
        feeds: &[CONDENSED_FEED, SECOND_FEED, THIRD_FEED],
        loads: Some(|l| {
            matches!(
                l,
                Load::DistributedForce(_) | Load::Remote { .. } | Load::Acceleration(_)
            )
        }),
        gives: &gives::GIVES,
        shows: Shows::Form(MECHANISM_ID),
        over_time: true,
        sensors: &[
            SensorKind::Form(Watched::new(MECHANISM_ID, "drive_torque")),
            SensorKind::Form(Watched::new(MECHANISM_ID, "drive_force")),
            SensorKind::Form(Watched::new(MECHANISM_ID, "drive_power")),
            SensorKind::Form(Watched::new(MECHANISM_ID, "joint_force")),
        ],
        first_sensors: 0,
        reads_density: true,
        settings: |kind| match kind {
            StudyKind::Form(f) => f.stamp_with_later(LATER),
            _ => String::new(),
        },
        ..PLAIN
    },
    settings: &[
        count("mechanism", "f_ana_mec_mechanism", [1, 1, 99]),
        number("time", "f_ana_mec_time", Q::Time, [1.0, 1e-6, 1e6]),
        count("kept", "f_ana_mec_kept", [200, 10, 2000]),
        Setting {
            id: "down",
            key: "f_ana_mec_down",
            takes: Takes::Choice {
                ids: &["none", "-z", "-y", "-x", "z", "y", "x"],
                keys: &[
                    "ana_mec_weightless",
                    "ana_mec_down_z",
                    "ana_mec_down_y",
                    "ana_mec_down_x",
                    "ana_toward_z",
                    "ana_toward_y",
                    "ana_toward_x",
                ],
                usual: 1,
            },
            when: always,
        },
        Setting {
            id: "accuracy",
            key: "f_ana_mec_accuracy",
            takes: Takes::Choice {
                ids: &["quick", "usual", "fine"],
                keys: &["ana_mec_quick", "ana_mec_usual", "ana_mec_fine"],
                usual: 1,
            },
            when: always,
        },
        Setting {
            id: "rest",
            key: "f_ana_mec_rest",
            takes: Takes::Switch(false),
            when: always,
        },
        Setting {
            when: |s| s.is_on("rest"),
            ..count("small", "f_ana_mec_small", [6, 1, 100])
        },
    ],
    list: Some(joints::JOINTS),
    joints: true,
    loads: &[&CONTACT, &SPRING, &TABLE_FORCE, &TEETH, &BELT, &CAM],
    fields: &[&gives::SPEED],
    tables: gives::TABLES,
    charts: gives::CHARTS,
    moves: Moves::TrueSize,
    sized: false,
};
