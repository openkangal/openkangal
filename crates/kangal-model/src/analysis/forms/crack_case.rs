// SPDX-License-Identifier: AGPL-3.0-or-later
//! Crack study: a crack put into the mesh of a part, how hard its front is
//! pulled place by place, whether it holds, and how it grows by the shape the
//! part gives it (docs/design/cracks.md, "Crack"). The part is held and
//! loaded as the static case it goes on from says.

use super::crack_growth::{length, number, switch, LARGEST_K};
use super::crack_place::{CRACK_PLACE, ENTERING, ENTERS};
use super::{always, ChartForm, Moves, Setting, Settings, StudyForm, TableForm, Takes};
use super::{Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::LOADED_NEEDED;
use crate::analysis::kinds::{has_all, Family, Held, Kind, Shows, StudyKind};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property, StudyKind as Needing};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_3};

const ID: &str = "crack_case";
/// Came after files were saved.
const LATER: &[&str] = &[
    "enters",
    "rings",
    "metal",
    "load_up_to",
    "load_parts",
    "tear_factor",
    "tear_exponent",
    "tear_last",
    "tear_steps",
    "turning",
];

const fn count(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

fn is_inside(s: &Settings) -> bool {
    s.chosen("shape") == "inside"
}

fn grows(s: &Settings) -> bool {
    s.is_on("repeats")
}

/// Under loads that come and go the metal is taken as elastic.
fn yields(s: &Settings) -> bool {
    !grows(s) && s.chosen("metal") == "yields"
}

fn tears(s: &Settings) -> bool {
    !grows(s) && s.chosen("metal") == "tears"
}

pub static CRACK_CASE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Crack",
        family: Family::Life,
        question: "map_ask_crack_case",
        command: "ana_case_crack",
        prompt: "prompt_ana_case_crack",
        held: Held::ByInputs,
        needs_load: Some((|l| l.is_form(CRACK_PLACE.id), "ana_missing_crack_place")),
        has_values: |m| m.young_modulus > 0.0 && has_all(Needing::Crack, m),
        needing: |kind| {
            let own = Needs::of(Needing::Crack);
            let form = kind.form();
            // Where it yields it follows the curve or a special law; rubber stays elastic.
            let own = match form.is_some_and(|f| yields(&f.settings)) {
                true => (own.refine(Property::StressStrain))
                    .refine(Property::SpecialLaw)
                    .refine(Property::Rubber),
                false => own,
            };
            let repeats = |k: StudyKind| Some(grows(&k.form()?.settings));
            Some(match repeats(kind) {
                Some(true) => own.require(Property::CrackGrowth),
                _ => own,
            })
        },
        feeds: &[LOADED_NEEDED],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "safety")),
            SensorKind::Form(Watched::new(ID, LARGEST_K)),
            SensorKind::Form(Watched::new(ID, "life")),
        ],
        first_sensors: 2,
        settings: |kind| match kind {
            StudyKind::Form(f) => f.stamp_with_later(LATER),
            _ => String::new(),
        },
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "shape",
            key: "f_ana_crack_shape",
            takes: Takes::Choice {
                ids: &["round", "inside", "through", "side"],
                keys: &[
                    "ana_crack_round",
                    "ana_crack_inside",
                    "ana_crack_through",
                    "ana_crack_along_wall",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: |s| s.chosen("shape") != "through",
            ..length("depth", "f_ana_crack_depth", 2.0)
        },
        Setting {
            when: |s| s.chosen("shape") != "side",
            ..length("length", "f_ana_crack_half_length", 2.0)
        },
        Setting {
            when: is_inside,
            ..length("below", "f_ana_crack_below", 5.0)
        },
        number(
            "around",
            "f_ana_crack_around",
            Q::Angle,
            [0.0, -FRAC_PI_2, FRAC_PI_2],
        ),
        number(
            "leaning",
            "f_ana_crack_leaning",
            Q::Angle,
            [0.0, -FRAC_PI_3, FRAC_PI_3],
        ),
        count("elements", "f_ana_crack_elements", [6, 3, 30]),
        count("rings", "f_ana_crack_rings", [4, 2, 8]),
        Setting {
            when: |s| !yields(s),
            ..number(
                "reference",
                "f_ana_crack_reference",
                Q::Pressure,
                [0.0, 0.0, 1e5],
            )
        },
        ENTERS,
        ENTERING,
        switch("repeats", "f_ana_crack_repeats", false),
        Setting {
            id: "metal",
            key: "f_ana_crack_metal",
            takes: Takes::Choice {
                ids: &["elastic", "yields", "tears"],
                keys: &[
                    "ana_crack_metal_elastic",
                    "ana_crack_metal_yields",
                    "ana_crack_metal_tears",
                ],
                usual: 0,
            },
            when: |s| !grows(s),
        },
        Setting {
            when: yields,
            ..number(
                "load_up_to",
                "f_ana_crack_load_up_to",
                Q::Real,
                [2.0, 0.1, 100.0],
            )
        },
        Setting {
            when: yields,
            ..count("load_parts", "f_ana_crack_load_parts", [8, 2, 40])
        },
        // What a metal holds as it tears has no usual value.
        Setting {
            when: tears,
            ..number(
                "tear_factor",
                "f_ana_crack_tear_factor",
                Q::Real,
                [0.0, 0.0, 1e6],
            )
        },
        Setting {
            when: tears,
            ..number(
                "tear_exponent",
                "f_ana_crack_tear_exponent",
                Q::Real,
                [0.0, 0.0, 0.99],
            )
        },
        Setting {
            when: tears,
            ..number(
                "tear_last",
                "f_ana_crack_tear_last",
                Q::Length,
                [0.0, 0.0, 1e4],
            )
        },
        Setting {
            when: tears,
            ..count("tear_steps", "f_ana_crack_tear_steps", [4, 1, 20])
        },
        Setting {
            when: grows,
            ..number("ratio", "f_ana_crack_ratio", Q::Real, [0.0, -100.0, 0.99])
        },
        Setting {
            when: grows,
            ..switch("held_open", "f_ana_crack_held_open", false)
        },
        Setting {
            when: grows,
            ..count("steps", "f_ana_crack_steps", [6, 2, 60])
        },
        Setting {
            when: grows,
            ..number("step", "f_ana_crack_step", Q::Real, [0.15, 0.02, 0.5])
        },
        Setting {
            when: grows,
            ..switch("turning", "f_ana_crack_turning", false)
        },
        Setting {
            when: grows,
            ..number("wanted", "f_ana_crack_wanted", Q::Real, [0.0, 0.0, 1e12])
        },
    ],
    list: None,
    joints: false,
    loads: &[&CRACK_PLACE],
    fields: &[],
    tables: &[
        TableForm {
            id: "front",
            name: "f_ana_crack_front_table",
            columns: &[
                ("ana_col_crack_way", Q::Length),
                ("ana_col_k1", Q::StressIntensity),
                ("ana_col_k2", Q::StressIntensity),
                ("ana_col_k3", Q::StressIntensity),
                ("ana_col_crack_energy", Q::Real),
                ("ana_col_crack_spread", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "growth",
            name: "f_ana_crack_growth_table",
            columns: &[
                ("ana_col_cycles", Q::Real),
                ("ana_col_crack_moved", Q::Length),
                ("ana_col_stress_intensity", Q::StressIntensity),
                ("ana_col_crack_safety", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "loads",
            name: "f_ana_crack_loads_table",
            columns: &[
                ("ana_col_crack_times", Q::Real),
                ("ana_col_crack_energy", Q::Real),
                ("ana_col_stress_intensity", Q::StressIntensity),
                ("ana_col_toughness_used", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "tearing",
            name: "f_ana_crack_tearing_table",
            columns: &[
                ("ana_col_crack_torn", Q::Length),
                ("ana_col_crack_energy", Q::Real),
                ("ana_col_crack_holds", Q::Real),
                ("ana_col_crack_rests", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "front",
            name: "f_ana_crack_front_chart",
            x: ("ana_col_crack_way", Q::Length),
            y: ("ana_col_stress_intensity", Q::StressIntensity),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "shape",
            name: "f_ana_crack_shape_chart",
            x: ("ana_axis_crack_along", Q::Length),
            y: ("ana_axis_crack_into", Q::Length),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "size",
            name: "f_ana_crack_moved_chart",
            x: ("ana_col_cycles", Q::Real),
            y: ("ana_col_crack_moved", Q::Length),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "loads",
            name: "f_ana_crack_loads_chart",
            x: ("ana_col_crack_times", Q::Real),
            y: ("ana_col_crack_energy", Q::Real),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "tearing",
            name: "f_ana_crack_tearing_chart",
            x: ("ana_col_crack_torn", Q::Length),
            y: ("ana_col_crack_energy", Q::Real),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Loaded,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("safety", "ana_crack_safety", "Crack Safety", Q::Real),
        told("life", "ana_crack_life", "Cycles To Fracture", Q::Real),
        told(
            LARGEST_K,
            "ana_largest_k",
            "Largest Stress Intensity",
            Q::StressIntensity,
        ),
        told("k1", "ana_crack_k1", "Opening", Q::StressIntensity),
        told("k2", "ana_crack_k2", "Sliding", Q::StressIntensity),
        told("k3", "ana_crack_k3", "Tearing", Q::StressIntensity),
        told("energy", "ana_crack_energy", "Energy Of Growth", Q::Real),
        told("turns", "ana_crack_turns", "Turn Of The Crack", Q::Angle),
        told("spread", "ana_crack_spread", "Spread Of The Rings", Q::Real),
        told(
            "toughness_used",
            "ana_toughness_used",
            "Toughness Used",
            Q::Real,
        ),
        told(
            "strength_used",
            "ana_strength_used",
            "Strength Used",
            Q::Real,
        ),
        told("moved", "ana_crack_moved", "Growth", Q::Length),
        told("area", "ana_crack_area", "Area Of The Crack", Q::Area),
        told(
            "tears_at",
            "ana_crack_tears_at",
            "Load It Tears Away At",
            Q::Real,
        ),
        told("torn", "ana_crack_torn", "Torn By Then", Q::Length),
    ],
    fields: &[Shown::VonMises, Shown::Displacement, Shown::PrincipalMax],
    step: None,
};
