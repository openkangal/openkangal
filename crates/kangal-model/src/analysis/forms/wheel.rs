// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheel Vibration study: a wheel computed on one of its sectors, its stress
//! while it turns and its motions by the number of waves around it
//! (docs/design/bladed-wheel-case.md).

use super::{always, ChartForm, LoadForm, Moves, Setting, StudyForm, Symbol, TableForm, Takes};
use super::{Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice, TEMPERATURE};
use crate::analysis::kinds::gives_temperature;
use crate::analysis::kinds::{Family, Held, Kind, Shows};
use crate::analysis::{FacesNeeded, Load, Restraint, SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "bladed_wheel";
const CUTS_ID: &str = "sector_cuts";
/// 1/min.
const FASTEST: f64 = 1e6;

/// The faces a sector was cut out along, both sides in one load.
pub(super) static CUTS: LoadForm = LoadForm {
    id: CUTS_ID,
    base: "Sector Cuts",
    command: "ana_sector_cuts",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_wheel_case",
};

const fn count(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

pub static WHEEL: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Wheel Vibration",
        family: Family::Vibration,
        question: "map_ask_bladed_wheel",
        command: "ana_case_bladed_wheel",
        prompt: "prompt_ana_case_bladed_wheel",
        held: Held::Must,
        restraints: |r| {
            matches!(
                r,
                Restraint::Clamp
                    | Restraint::SurfaceSlider
                    | Restraint::Directions { .. }
                    | Restraint::Elastic { .. }
            )
        },
        loads: Some(|l| matches!(l, Load::Pressure(_) | Load::Temperature(_))),
        needs_load: Some((|l| l.is_form(CUTS_ID), "ana_missing_cuts")),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |_| Some(Needs::of(Needing::Frequency)),
        feeds: &[Feed {
            what: TEMPERATURE,
            name: "ana_feed_temperature",
            row: "f_ana_feed_temperature",
            needed: None,
            from: |s| gives_temperature(s.kind),
            same_mesh: false,
            adds_up: false,
            choice: FeedChoice::Moment,
        }],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "lowest")),
            SensorKind::Form(Watched::new(ID, "nearest_order")),
            SensorKind::MaxVonMises,
            SensorKind::Mass,
            SensorKind::VonMisesAway,
            SensorKind::SafetyAway,
        ],
        first_sensors: 2,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        count("sectors", "f_ana_wheel_sectors", [12, 3, 1000]),
        Setting {
            id: "axis",
            key: "f_ana_wheel_axis",
            takes: Takes::Choice {
                ids: &["x", "y", "z"],
                keys: &["ana_toward_x", "ana_toward_y", "ana_toward_z"],
                usual: 2,
            },
            when: always,
        },
        Setting {
            id: "speed",
            key: "f_ana_wheel_speed",
            takes: Takes::Number {
                quantity: Q::AngularVelocity,
                usual: 0.0,
                least: 0.0,
                most: FASTEST,
            },
            when: always,
        },
        Setting {
            when: |s| s.get("speed") > 0.0,
            ..count("speeds", "f_ana_wheel_speeds", [1, 1, 12])
        },
        count("modes", "f_ana_wheel_modes", [3, 1, 20]),
        count("waves", "f_ana_wheel_waves", [6, 0, 500]),
        Setting {
            when: |s| s.get("speed") > 0.0,
            ..count("order", "f_ana_wheel_order", [0, 0, 1000])
        },
    ],
    list: None,
    joints: false,
    loads: &[&CUTS],
    fields: &[],
    tables: &[TableForm {
        id: "modes",
        name: "f_ana_wheel_mode_table",
        columns: &[
            ("ana_col_waves", Q::Real),
            ("ana_col_mode_number", Q::Real),
            ("ana_col_wheel_frequency", Q::Frequency),
            ("ana_col_runs", Q::Real),
            ("ana_col_order_speed", Q::AngularVelocity),
        ],
        of_steps: true,
    }],
    charts: &[ChartForm {
        id: "over_speed",
        name: "f_ana_wheel_chart",
        x: ("ana_axis_wheel_speed", Q::AngularVelocity),
        y: ("ana_col_wheel_frequency", Q::Frequency),
        logarithmic: [false; 2],
    }],
    moves: Moves::Swinging,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
        told(
            "lowest",
            "ana_wheel_lowest",
            "Lowest Frequency",
            Q::Frequency,
        ),
        told(
            "nearest_order",
            "ana_wheel_nearest",
            "Nearest Resonance",
            Q::AngularVelocity,
        ),
        told(
            "max_von_mises",
            "ana_max_von_mises",
            "Largest von Mises",
            Q::Pressure,
        ),
        told(
            "max_displacement",
            "ana_max_displacement",
            "Largest Displacement",
            Q::Length,
        ),
        told("safety", "ana_wheel_safety", "Safety Factor, Hot", Q::Real),
    ],
    fields: &[Shown::Displacement, Shown::VonMises],
    step: Some(("ana_mode", Q::Frequency)),
};
