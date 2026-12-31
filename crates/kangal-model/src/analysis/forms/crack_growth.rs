// SPDX-License-Identifier: AGPL-3.0-or-later
//! Crack Growth study: does a crack of a size that was found hold, how large
//! may it be, and how often can the load come until it breaks; by formulas,
//! without a mesh (docs/design/cracks.md, "Crack Growth").

use super::crack_blocks::CRACK_BLOCKS;
use super::crack_place::{CRACK_PLACE, ENTERING, ENTERS};
use super::{always, ChartForm, Moves, Setting, StudyForm, TableForm, Takes, Watched, PLAIN};
use crate::analysis::course_feeds::COURSE_FEED;
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice, SOLUTION};
use crate::analysis::kinds::{has_all, Basis, Family, Held, Kind, Shows, StudyKind};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property, StudyKind as Needing};

const ID: &str = "crack_growth";
/// Came after files were saved.
const LATER: &[&str] = &["loads", "enters", "smooth"];

/// The number every study of a crack gives for its front.
pub const LARGEST_K: &str = "largest_k";

pub(super) const fn number(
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

pub(super) const fn length(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Length, [usual, 1e-3, 1e6])
}

pub(super) const fn switch(id: &'static str, key: &'static str, on: bool) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(on),
        when: always,
    }
}

fn is_curved(s: &super::Settings) -> bool {
    !matches!(s.chosen("shape"), "through" | "side" | "hole_through")
}

fn is_at_hole(s: &super::Settings) -> bool {
    s.chosen("shape").starts_with("hole")
}

fn is_typed(s: &super::Settings) -> bool {
    s.chosen("stress") == "typed"
}

/// Do unlike cycles come?
fn is_mixed(s: &super::Settings) -> bool {
    s.is_on("repeats") && s.chosen("loads") != "even"
}

pub static CRACK_GROWTH: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Crack Growth",
        family: Family::Life,
        question: "map_ask_crack_growth",
        command: "ana_case_crack_growth",
        prompt: "prompt_ana_case_crack_growth",
        basis: Basis::Own,
        held: Held::ByInputs,
        has_values: |m| has_all(Needing::Crack, m),
        needing: |kind| {
            let own = Needs::of(Needing::Crack);
            let repeats = |k: StudyKind| Some(k.form()?.settings.is_on("repeats"));
            Some(match repeats(kind) {
                Some(true) => own.require(Property::CrackGrowth),
                _ => own,
            })
        },
        feeds: &[
            Feed {
                what: SOLUTION,
                name: "ana_feed_solution",
                row: "f_ana_crack_feed",
                needed: None,
                from: |s| s.stress_follows_loads(),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Factor,
            },
            COURSE_FEED,
        ],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "safety")),
            SensorKind::Form(Watched::new(ID, "life")),
            SensorKind::Form(Watched::new(ID, LARGEST_K)),
            SensorKind::Form(Watched::new(ID, "critical_length")),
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
            // In the order of `kangal_crack::Shape::ALL`.
            takes: Takes::Choice {
                ids: &[
                    "face",
                    "edge",
                    "inside",
                    "hole_corner",
                    "hole_bore",
                    "through",
                    "side",
                    "hole_through",
                ],
                keys: &[
                    "ana_crack_face",
                    "ana_crack_edge",
                    "ana_crack_inside",
                    "ana_crack_hole_corner",
                    "ana_crack_hole_bore",
                    "ana_crack_through",
                    "ana_crack_side",
                    "ana_crack_hole_through",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: is_curved,
            ..length("depth", "f_ana_crack_depth", 1.0)
        },
        length("length", "f_ana_crack_length", 2.0),
        Setting {
            when: is_at_hole,
            ..length("hole", "f_ana_crack_hole", 10.0)
        },
        Setting {
            when: is_at_hole,
            ..switch("both_sides", "f_ana_crack_both_sides", false)
        },
        Setting {
            id: "stress",
            key: "f_ana_crack_stress",
            takes: Takes::Choice {
                ids: &["typed", "case"],
                keys: &["ana_crack_typed", "ana_crack_of_case"],
                usual: 1,
            },
            when: always,
        },
        Setting {
            when: is_typed,
            ..number("pull", "f_ana_crack_pull", Q::Pressure, [100.0, 0.0, 1e5])
        },
        Setting {
            when: is_typed,
            ..number(
                "bending",
                "f_ana_crack_bending",
                Q::Pressure,
                [0.0, 0.0, 1e5],
            )
        },
        Setting {
            when: |s| !is_typed(s),
            ..switch("measured", "f_ana_crack_measured", true)
        },
        Setting {
            when: |s| is_typed(s) || !s.is_on("measured"),
            ..length("thickness", "f_ana_crack_thickness", 10.0)
        },
        Setting {
            when: |s| is_typed(s) || !s.is_on("measured"),
            ..length("width", "f_ana_crack_width", 100.0)
        },
        // The formulas at a hole take the stress far from it.
        Setting {
            when: |s| !is_at_hole(s),
            ..ENTERS
        },
        Setting {
            when: |s| !is_at_hole(s) && s.chosen("enters") == "typed",
            ..ENTERING
        },
        // Read below a face of the part only.
        Setting {
            when: |s| !is_typed(s) && !is_at_hole(s) && s.chosen("shape") != "inside",
            ..number("smooth", "f_ana_crack_smooth", Q::Pressure, [0.0, 0.0, 1e5])
        },
        switch("repeats", "f_ana_crack_repeats", true),
        Setting {
            id: "loads",
            key: "f_ana_crack_loads",
            takes: Takes::Choice {
                ids: &["even", "blocks", "table"],
                keys: &[
                    "ana_crack_even_loads",
                    "ana_crack_block_loads",
                    "ana_crack_table_loads",
                ],
                usual: 0,
            },
            when: |s| s.is_on("repeats"),
        },
        Setting {
            when: is_mixed,
            ..switch("slowing", "f_ana_crack_slowing", false)
        },
        Setting {
            when: |s| is_mixed(s) && s.is_on("slowing"),
            ..number(
                "slowing_exponent",
                "f_ana_crack_slowing_exponent",
                Q::Real,
                [1.3, 0.0, 10.0],
            )
        },
        Setting {
            when: |s| s.is_on("repeats") && s.chosen("loads") == "even",
            ..number("ratio", "f_ana_crack_ratio", Q::Real, [0.0, -100.0, 0.99])
        },
        Setting {
            when: |s| s.is_on("repeats"),
            ..switch("held_open", "f_ana_crack_held_open", false)
        },
        Setting {
            when: |s| s.is_on("repeats"),
            ..number("wanted", "f_ana_crack_wanted", Q::Real, [0.0, 0.0, 1e12])
        },
    ],
    list: None,
    joints: false,
    loads: &[&CRACK_PLACE, &CRACK_BLOCKS],
    fields: &[],
    tables: &[
        TableForm {
            id: "front",
            name: "f_ana_crack_front_table",
            columns: &[
                ("ana_col_crack_angle", Q::Angle),
                ("ana_col_stress_intensity", Q::StressIntensity),
                ("ana_col_toughness_used", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "growth",
            name: "f_ana_crack_growth_table",
            columns: &[
                ("ana_col_cycles", Q::Real),
                ("ana_col_crack_shape", Q::Real),
                ("ana_col_crack_depth", Q::Length),
                ("ana_col_crack_length", Q::Length),
                ("ana_col_k_deep", Q::StressIntensity),
                ("ana_col_k_face", Q::StressIntensity),
                ("ana_col_crack_safety", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "size",
            name: "f_ana_crack_size_chart",
            x: ("ana_col_cycles", Q::Real),
            y: ("ana_axis_crack_size", Q::Length),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "diagram",
            name: "f_ana_crack_diagram",
            x: ("ana_axis_strength_used", Q::Real),
            y: ("ana_axis_toughness_used", Q::Real),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "front",
            name: "f_ana_crack_front_chart",
            x: ("ana_col_crack_angle", Q::Angle),
            y: ("ana_col_stress_intensity", Q::StressIntensity),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Loaded,
    sized: false,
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
        told(
            "critical_depth",
            "ana_critical_depth",
            "Critical Depth",
            Q::Length,
        ),
        told(
            "critical_length",
            "ana_critical_length",
            "Critical Length",
            Q::Length,
        ),
        told(
            "through",
            "ana_crack_through_at",
            "Cycles Through The Wall",
            Q::Real,
        ),
        told("thickness", "ana_crack_wall", "Wall Thickness", Q::Length),
        told("width", "ana_crack_wall_width", "Wall Width", Q::Length),
        told(
            "starts_at",
            "ana_crack_starts_at",
            "Load A Crack Starts At",
            Q::Real,
        ),
        told(
            "start_length",
            "ana_crack_start_length",
            "Length Of The Material",
            Q::Length,
        ),
    ],
    fields: &[],
    step: None,
};
