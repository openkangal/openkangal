// SPDX-License-Identifier: AGPL-3.0-or-later
//! Burst Speed study: how fast a body may turn until it yields and until it bursts
//! (docs/design/burst.md).

use super::{always, ChartForm, FieldForm, Moves, Setting, StudyForm, TableForm, Takes};
use super::{FieldId, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice, SOLUTION};
use crate::analysis::kinds::{gives_temperature, Basis, Family, Held, Kind, Shows, CONSTANT};
use crate::analysis::{Load, SensorKind, Shown, Study, StudyKind};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property};

const ID: &str = "burst";

/// The temperatures the strengths are taken at.
pub const WARMTH: &str = "warmth";

/// The speed at which a place yields.
pub static YIELD_SPEED: FieldForm = FieldForm {
    id: "yield_speed",
    name: "ana_field_yield_speed",
    quantity: Q::AngularVelocity,
    is_size: true,
    is_directed: false,
    small_is_bad: true,
};

/// The von Mises stress at the running speed over the yield strength.
pub static YIELD_USED: FieldForm = FieldForm {
    id: "yield_used",
    name: "ana_field_yield_used",
    quantity: Q::Real,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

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

impl Study {
    /// Does something turn in it?
    pub fn turns(&self) -> bool {
        let spins = |l: &Load| matches!(l, Load::Rotation { speed, .. } if *speed != 0.0);
        self.loads.iter().any(|l| spins(&l.what))
    }
}

pub static BURST: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Burst Speed",
        family: Family::Structure,
        question: "map_ask_burst",
        command: "ana_case_burst",
        prompt: "prompt_ana_case_burst",
        basis: Basis::Solutions,
        held: Held::ByInputs,
        // What is missing is said by name when it is computed.
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |_| {
            let own = Needs::default().require(Property::Density);
            let own = own.require(Property::YieldStrength);
            Some(own.require(Property::TensileStrength))
        },
        feeds: &[
            Feed {
                what: SOLUTION,
                name: "ana_feed_spin",
                row: "f_ana_feed_spin",
                needed: Some("ana_missing_spin"),
                from: |s| s.kind == StudyKind::Static && s.turns() && s.stress_follows_loads(),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Whole,
            },
            Feed {
                what: CONSTANT,
                name: "ana_feed_stays",
                row: "f_ana_feed_stays",
                needed: None,
                from: |s| s.gives_stress() && !s.turns(),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Whole,
            },
            Feed {
                what: WARMTH,
                name: "ana_feed_warmth",
                row: "f_ana_feed_warmth",
                needed: None,
                from: |s| gives_temperature(s.kind),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Moment,
            },
        ],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "burst_times")),
            SensorKind::Form(Watched::new(ID, "burst_speed")),
            SensorKind::Form(Watched::new(ID, "yield_times")),
            SensorKind::Form(Watched::new(ID, "yield_speed")),
            SensorKind::Form(Watched::new(ID, "mean_hoop")),
        ],
        first_sensors: 3,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        // Discs that were burst: `kangal_rotor::burst::EARLIEST`.
        number("factor", "f_ana_burst_factor", Q::Real, [0.75, 0.1, 1.0]),
        // 14 CFR 33.27 (b)(1) asks this of rotors in aircraft.
        number(
            "overspeed",
            "f_ana_burst_over",
            Q::Real,
            [120.0, 100.0, 1000.0],
        ),
        number("carried", "f_ana_burst_carried", Q::Mass, [0.0, 0.0, 1e6]),
        Setting {
            when: |s| s.get("carried") > 0.0,
            ..number("radius", "f_ana_burst_radius", Q::Length, [100.0, 0.0, 1e6])
        },
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[&YIELD_SPEED, &YIELD_USED],
    tables: &[TableForm {
        id: "bodies",
        name: "f_ana_burst_bodies",
        columns: &[
            ("ana_rep_name", Q::Real),
            ("ana_col_burst_section", Q::Area),
            ("ana_col_burst_hoop", Q::Pressure),
            ("ana_col_burst_tensile", Q::Pressure),
            ("ana_col_burst_alone", Q::AngularVelocity),
            ("ana_col_burst_yields", Q::AngularVelocity),
        ],
        of_steps: false,
    }],
    charts: &[ChartForm {
        id: "stress",
        name: "f_ana_burst_chart",
        x: ("ana_axis_burst_speed", Q::AngularVelocity),
        y: ("ana_axis_burst_stress", Q::Pressure),
        logarithmic: [false; 2],
    }],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("running", "ana_burst_running", "Speed", Q::AngularVelocity),
        told(
            "burst_speed",
            "ana_burst_speed",
            "Burst Speed",
            Q::AngularVelocity,
        ),
        told("burst_times", "ana_burst_times", "Burst Margin", Q::Real),
        told(
            "yield_speed",
            "ana_yield_speed",
            "Yield Speed",
            Q::AngularVelocity,
        ),
        told("yield_times", "ana_yield_times", "Yield Margin", Q::Real),
        told(
            "bore_speed",
            "ana_bore_speed",
            "Yield Speed of the Bore",
            Q::AngularVelocity,
        ),
        told(
            "mean_hoop",
            "ana_mean_hoop",
            "Mean Hoop Stress",
            Q::Pressure,
        ),
        told("section", "ana_burst_section", "Section", Q::Area),
    ],
    fields: &[
        Shown::Form(FieldId(&YIELD_SPEED)),
        Shown::Form(FieldId(&YIELD_USED)),
        Shown::VonMises,
    ],
    step: None,
};
