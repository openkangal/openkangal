// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep Life study: how long a hot part under load lasts, over any course of
//! loads and temperatures, with the cycles in it
//! (docs/design/creep-life.md).

use super::{always, ChartForm, FieldForm, Moves, Setting, Settings, StudyForm, TableForm, Takes};
use super::{FieldId, Watched, PLAIN};
use crate::analysis::course_feeds::COURSE_FEED;
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice, SOLUTION};
use crate::analysis::kinds::{gives_temperature, Basis, Family, Held, Kind, Shows, CONSTANT};
use crate::analysis::{SensorKind, Shown, StudyKind};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property, StudyKind as Needing};

const ID: &str = "creep_life";

/// All the temperatures of a study of heat, moment by moment.
pub const COURSE_OF_HEAT: &str = "course_of_heat";

/// Where loads and temperatures over time come from.
pub const LOADS_FROM: [&str; 3] = ["steady", "table", "study"];
pub const HEAT_FROM: [&str; 3] = ["even", "table", "study"];
/// How cycles are counted.
pub const CYCLES: [&str; 3] = ["none", "stress", "strain"];
/// How the damages of creep and cycles go together.
pub const TOGETHER: [&str; 4] = ["sum", "corner_030", "corner_010", "own"];

const fn field(id: &'static str, name: &'static str, quantity: Q, small_is_bad: bool) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size: true,
        is_directed: false,
        small_is_bad,
    }
}

/// Runs until rupture.
pub static RUNS: FieldForm = field("creep_runs", "ana_field_creep_runs", Q::Real, true);
/// Shares of the life after the wanted runs: of creep, of cycles, of both.
pub static BY_CREEP: FieldForm = field("creep_share", "ana_field_creep_share", Q::Real, false);
pub static BY_CYCLES: FieldForm = field("cycle_share", "ana_field_cycle_share", Q::Real, false);
pub static USED: FieldForm = field("life_used", "ana_field_life_used", Q::Real, false);
/// The creep strain after the wanted runs, %.
pub static GROWN: FieldForm = field("creep_grown", "ana_field_creep_grown", Q::Real, false);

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

const fn choice(
    id: &'static str,
    key: &'static str,
    ids: &'static [&'static str],
    keys: &'static [&'static str],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Choice {
            ids,
            keys,
            usual: 0,
        },
        when: always,
    }
}

fn is(s: &Settings, id: &str, name: &str) -> bool {
    s.chosen(id) == name
}

fn own_corner(s: &Settings) -> bool {
    !is(s, "cycles", "none") && is(s, "together", "own")
}

pub static CREEP_LIFE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Creep Life",
        family: Family::Life,
        question: "map_ask_creep_life",
        command: "ana_case_creep_life",
        prompt: "prompt_ana_case_creep_life",
        basis: Basis::Solutions,
        held: Held::ByInputs,
        // What is missing is said by name when it is computed.
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |kind| {
            let mut own = Needs::of(Needing::Creep);
            let cycles = kind.form().map(|f| f.settings.chosen("cycles"));
            own.useful.extend(match cycles {
                Some("stress") => &[Property::SnCurve, Property::TensileStrength][..],
                Some("strain") => &[
                    Property::Elasticity,
                    Property::StrainLife,
                    Property::CyclicCurve,
                ],
                _ => &[],
            });
            if cycles == Some("stress") {
                own.refining.insert(Property::MeanSensitivity);
            }
            Some(own)
        },
        feeds: &[
            Feed {
                what: SOLUTION,
                name: "ana_feed_solution",
                row: "f_ana_feed_stresses",
                needed: Some("ana_missing_creep_stresses"),
                from: |s| s.stress_follows_loads() || matches!(s.kind, StudyKind::Nonlinear(_)),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Factor,
            },
            Feed {
                what: CONSTANT,
                name: "ana_feed_constant",
                row: "f_ana_feed_constant",
                needed: None,
                from: |s| s.gives_stress(),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Whole,
            },
            Feed {
                what: COURSE_OF_HEAT,
                name: "ana_feed_course_of_heat",
                row: "f_ana_feed_course_of_heat",
                needed: None,
                from: |s| gives_temperature(s.kind),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Whole,
            },
            COURSE_FEED,
        ],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "used")),
            SensorKind::Form(Watched::new(ID, "life_hours")),
            SensorKind::Form(Watched::new(ID, "life_runs")),
            SensorKind::Form(Watched::new(ID, "strain")),
            SensorKind::Form(Watched::new(ID, "reserve")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        choice(
            "loads",
            "f_ana_creep_loads",
            &LOADS_FROM,
            &[
                "ana_creep_steady",
                "ana_creep_loads_table",
                "ana_creep_loads_study",
            ],
        ),
        choice(
            "heat",
            "f_ana_creep_heat",
            &HEAT_FROM,
            &[
                "ana_creep_even",
                "ana_creep_heat_table",
                "ana_creep_heat_study",
            ],
        ),
        Setting {
            when: |s| is(s, "heat", "even"),
            ..number(
                "temperature",
                "f_ana_creep_temperature",
                Q::Temperature,
                [873.15, 1.0, 4000.0],
            )
        },
        // A table of the loads says itself how long a run is.
        Setting {
            when: |s| !is(s, "loads", "table"),
            ..number(
                "hours",
                "f_ana_creep_run_hours",
                Q::Real,
                [1000.0, 1e-6, 1e8],
            )
        },
        number("wanted", "f_ana_creep_wanted", Q::Real, [1.0, 1e-6, 1e9]),
        Setting {
            takes: Takes::Switch(true),
            ..number("stops", "f_ana_creep_stops", Q::Real, [1.0; 3])
        },
        number("strain", "f_ana_creep_strain", Q::Real, [1.0, 0.0, 50.0]),
        number("errors", "f_ana_creep_errors", Q::Real, [1.65, 0.0, 5.0]),
        number(
            "principal",
            "f_ana_creep_principal",
            Q::Real,
            [0.0, 0.0, 1.0],
        ),
        choice(
            "cycles",
            "f_ana_creep_cycles",
            &CYCLES,
            &[
                "ana_creep_cycles_none",
                "ana_creep_cycles_stress",
                "ana_creep_cycles_strain",
            ],
        ),
        Setting {
            when: |s| !is(s, "cycles", "none"),
            ..choice(
                "together",
                "f_ana_creep_together",
                &TOGETHER,
                &[
                    "ana_creep_sum",
                    "ana_creep_corner_030",
                    "ana_creep_corner_010",
                    "ana_creep_corner_own",
                ],
            )
        },
        Setting {
            when: own_corner,
            ..number(
                "corner_cycles",
                "f_ana_creep_corner_cycles",
                Q::Real,
                [0.3, 0.001, 0.999],
            )
        },
        Setting {
            when: own_corner,
            ..number(
                "corner_creep",
                "f_ana_creep_corner_creep",
                Q::Real,
                [0.3, 0.001, 0.999],
            )
        },
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[&RUNS, &BY_CREEP, &BY_CYCLES, &USED, &GROWN],
    tables: &[
        TableForm {
            id: "pieces",
            name: "f_ana_creep_pieces",
            columns: &[
                ("ana_col_creep_from", Q::Real),
                ("ana_col_creep_to", Q::Real),
                ("ana_col_creep_stress", Q::Pressure),
                ("ana_col_creep_warmth", Q::Temperature),
                ("ana_col_creep_part", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "bodies",
            name: "f_ana_creep_bodies",
            columns: &[
                ("ana_rep_name", Q::Real),
                ("ana_col_creep_runs", Q::Real),
                ("ana_col_creep_used", Q::Real),
                ("ana_col_creep_grown", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[ChartForm {
        id: "used",
        name: "f_ana_creep_chart",
        x: ("ana_axis_creep_hours", Q::Real),
        y: ("ana_axis_creep_used", Q::Real),
        logarithmic: [false; 2],
    }],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("used", "ana_creep_used", "Life Used", Q::Real),
        told(
            "life_runs",
            "ana_creep_life_runs",
            "Runs to Rupture",
            Q::Real,
        ),
        told(
            "life_hours",
            "ana_creep_life_hours",
            "Hours to Rupture",
            Q::Real,
        ),
        told("by_creep", "ana_creep_by_creep", "Creep Damage", Q::Real),
        told("by_cycles", "ana_creep_by_cycles", "Cycle Damage", Q::Real),
        told("strain", "ana_creep_life_strain", "Creep Strain", Q::Real),
        told(
            "strain_hours",
            "ana_creep_strain_hours",
            "Hours to the Strain",
            Q::Real,
        ),
        told(
            "reserve",
            "ana_creep_reserve",
            "Heat Reserve",
            Q::TemperatureDifference,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&USED)),
        Shown::Form(FieldId(&RUNS)),
        Shown::Form(FieldId(&BY_CREEP)),
        Shown::Form(FieldId(&BY_CYCLES)),
        Shown::Form(FieldId(&GROWN)),
        Shown::VonMises,
        Shown::Temperature,
    ],
    step: None,
};
