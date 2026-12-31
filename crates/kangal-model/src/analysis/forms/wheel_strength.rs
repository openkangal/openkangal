// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheel Strength study: a wheel computed on one of its sectors, under loads
//! that stand on some sectors only, and by how much loads alike on all can
//! grow until it buckles (docs/design/wheel-strength.md).

use super::wheel::CUTS;
use super::{always, ChartForm, Moves, Setting, Settings, StudyForm, TableForm, Takes};
use super::{Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice, TEMPERATURE};
use crate::analysis::kinds::gives_temperature;
use crate::analysis::kinds::{Family, Held, Kind, Shows};
use crate::analysis::{Load, Restraint, SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "wheel_strength";
/// 1/min.
const FASTEST: f64 = 1e6;

const fn count(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

/// Are factors of buckling asked for? Only of loads alike on all sectors.
fn buckles(s: &Settings) -> bool {
    s.chosen("acts") == "all" && s.get("factors") > 0.0
}

pub static WHEEL_STRENGTH: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Wheel Strength",
        family: Family::Structure,
        question: "map_ask_wheel_strength",
        command: "ana_case_wheel_strength",
        prompt: "prompt_ana_case_wheel_strength",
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
        loads: Some(|l| {
            matches!(
                l,
                Load::Pressure(_)
                    | Load::DistributedForce(_)
                    | Load::NormalForce(_)
                    | Load::Temperature(_)
            )
        }),
        needs_load: Some((|l| l.is_form(CUTS.id), "ana_missing_cuts")),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |_| Some(Needs::of(Needing::Static)),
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
            SensorKind::MaxVonMises,
            SensorKind::Form(Watched::new(ID, "factor")),
            SensorKind::Mass,
            SensorKind::VonMisesAway,
            SensorKind::SafetyAway,
        ],
        first_sensors: 2,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        count("sectors", "f_ana_whs_sectors", [12, 3, 1000]),
        Setting {
            id: "axis",
            key: "f_ana_whs_axis",
            takes: Takes::Choice {
                ids: &["x", "y", "z"],
                keys: &["ana_toward_x", "ana_toward_y", "ana_toward_z"],
                usual: 2,
            },
            when: always,
        },
        Setting {
            id: "speed",
            key: "f_ana_whs_speed",
            takes: Takes::Number {
                quantity: Q::AngularVelocity,
                usual: 0.0,
                least: 0.0,
                most: FASTEST,
            },
            when: always,
        },
        Setting {
            id: "acts",
            key: "f_ana_whs_acts",
            takes: Takes::Choice {
                ids: &["all", "one", "each", "wave"],
                keys: &["ana_whs_all", "ana_whs_one", "ana_whs_each", "ana_whs_wave"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: |s| s.chosen("acts") == "each",
            ..count("each", "f_ana_whs_each", [2, 2, 1000])
        },
        Setting {
            when: |s| s.chosen("acts") == "wave",
            ..count("load_waves", "f_ana_whs_load_waves", [1, 1, 500])
        },
        Setting {
            when: |s| s.chosen("acts") == "all",
            ..count("factors", "f_ana_whs_factors", [0, 0, 10])
        },
        Setting {
            when: buckles,
            ..count("waves", "f_ana_whs_waves", [12, 0, 500])
        },
        Setting {
            id: "turns",
            key: "f_ana_whs_turns",
            takes: Takes::Switch(true),
            when: buckles,
        },
    ],
    list: None,
    joints: false,
    loads: &[&CUTS],
    fields: &[],
    tables: &[TableForm {
        id: "shown",
        name: "f_ana_whs_shown",
        columns: &[
            ("ana_col_whs_what", Q::Real),
            ("ana_col_whs_sector", Q::Real),
            ("ana_col_whs_stress", Q::Pressure),
            ("ana_col_whs_moved", Q::Length),
            ("ana_col_whs_waves", Q::Real),
            ("ana_col_whs_factor", Q::Real),
        ],
        of_steps: true,
    }],
    charts: &[
        ChartForm {
            id: "around",
            name: "f_ana_whs_around",
            x: ("ana_col_whs_sector", Q::Real),
            y: ("ana_col_whs_stress", Q::Pressure),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "factors",
            name: "f_ana_whs_over_waves",
            x: ("ana_col_whs_waves", Q::Real),
            y: ("ana_col_whs_factor", Q::Real),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Loaded,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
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
        told(
            "worst_sector",
            "ana_whs_worst",
            "Sector of Largest Stress",
            Q::Real,
        ),
        told("factor", "ana_whs_factor", "Buckling Factor", Q::Real),
        told(
            "factor_waves",
            "ana_whs_factor_waves",
            "Waves of Buckling",
            Q::Real,
        ),
        told("safety", "ana_whs_safety", "Safety Factor", Q::Real),
    ],
    fields: &[Shown::VonMises, Shown::Displacement],
    step: None,
};
