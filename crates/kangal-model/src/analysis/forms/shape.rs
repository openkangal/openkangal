// SPDX-License-Identifier: AGPL-3.0-or-later
//! Optimise Shape: where in a body the material should stay so that it bears
//! its loads (docs/design/optimise-shape.md).

use super::{always, ChartForm, LoadForm, Moves, Setting, Settings, StudyForm, Symbol, TableForm};
use super::{Takes, Watched, CARRIED_MASS, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Family, Held, Kind, Shows};
use crate::analysis::{FacesNeeded, Load, Restraint, SensorKind, Shown, StudyKind};
use crate::units::Quantity as Q;

const ID: &str = "optimise_shape";

/// What is asked for, in the order of the choice.
pub const GOALS: [&str; 4] = [
    "stiffest",
    "lightest_soft",
    "lightest_stress",
    "highest_tone",
];
/// How it is made.
pub const PROCESSES: [&str; 6] = [
    "any",
    "printed",
    "one_tool",
    "two_tools",
    "extruded",
    "milled",
];
/// From where a part is milled.
const TOOLS: [&str; 4] = ["both_ends", "four", "eight", "all_sides"];
/// What it learned to ask for after files were saved with it.
const LATER: &[&str] = &[
    "widest",
    "tools",
    "copies",
    "copies_axis",
    "copies_count",
    "folded",
];

pub(super) static KEEP: LoadForm = LoadForm {
    id: "keep_material",
    base: "Keep Material",
    command: "ana_keep_material",
    faces: FacesNeeded::Some,
    settings: &[length("depth", "f_ana_shape_keep_depth", 5.0)],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_shape_case",
};

pub(super) const fn length(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Length, [usual, 0.0, 1e4])
}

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

pub(super) const fn switch(id: &'static str, key: &'static str, usual: bool) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(usual),
        when: always,
    }
}

pub(super) const fn choice(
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

fn aims(s: &Settings, goal: usize) -> bool {
    s.chosen("goal") == GOALS[goal]
}

fn milled(s: &Settings) -> bool {
    s.chosen("process") == "milled"
}

fn copied(s: &Settings) -> bool {
    s.count("copies") > 0
}

const fn times(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

// What a shape must respect whatever is wanted of it; Optimise Heat Path asks
// for the same.
pub(super) const DEPTH: Setting = length("depth", "f_ana_shape_depth", 0.0);
pub(super) const VOXEL: Setting = length("voxel", "f_ana_shape_voxel", 0.0);
pub(super) const MEMBER: Setting = length("member", "f_ana_shape_member", 0.0);
/// 0: any.
pub(super) const WIDEST: Setting = length("widest", "f_ana_shape_widest", 0.0);
pub(super) const SAME_X: Setting = switch("same_x", "f_ana_shape_same_x", false);
pub(super) const SAME_Y: Setting = switch("same_y", "f_ana_shape_same_y", false);
pub(super) const SAME_Z: Setting = switch("same_z", "f_ana_shape_same_z", false);
pub(super) const COPIES: Setting = choice(
    "copies",
    "f_ana_shape_copies",
    &["none", "along", "about"],
    &[
        "ana_shape_copies_none",
        "ana_shape_copies_along",
        "ana_shape_copies_about",
    ],
);
pub(super) const COPIES_AXIS: Setting = Setting {
    when: copied,
    ..choice(
        "copies_axis",
        "f_ana_shape_copies_axis",
        &["x", "y", "z"],
        &["ana_shape_axis_x", "ana_shape_axis_y", "ana_shape_axis_z"],
    )
};
pub(super) const COPIES_COUNT: Setting = Setting {
    when: copied,
    ..times("copies_count", "f_ana_shape_copies_count", [4, 2, 360])
};
pub(super) const FOLDED: Setting = Setting {
    when: |s| s.chosen("copies") == "about",
    ..switch("folded", "f_ana_shape_folded", false)
};
pub(super) const PROCESS: Setting = choice(
    "process",
    "f_ana_shape_process",
    &PROCESSES,
    &[
        "ana_shape_any",
        "ana_shape_printed",
        "ana_shape_one_tool",
        "ana_shape_two_tools",
        "ana_shape_extruded",
        "ana_shape_milled",
    ],
);
pub(super) const TOOLS_FROM: Setting = Setting {
    when: milled,
    ..choice(
        "tools",
        "f_ana_shape_tools",
        &TOOLS,
        &[
            "ana_shape_tools_ends",
            "ana_shape_tools_four",
            "ana_shape_tools_eight",
            "ana_shape_tools_all",
        ],
    )
};
pub(super) const ALONG: Setting = Setting {
    id: "along",
    key: "f_ana_shape_along",
    takes: Takes::Choice {
        ids: &["x", "-x", "y", "-y", "z", "-z"],
        keys: &[
            "ana_shape_plus_x",
            "ana_shape_minus_x",
            "ana_shape_plus_y",
            "ana_shape_minus_y",
            "ana_shape_plus_z",
            "ana_shape_minus_z",
        ],
        usual: 4,
    },
    when: |s| s.count("process") > 0 && !(milled(s) && s.chosen("tools") == "all_sides"),
};
pub(super) const ROUNDS: Setting = times("rounds", "f_ana_shape_rounds", [120, 5, 1000]);
pub(super) const SMOOTH: Setting = number("smooth", "f_ana_shape_smooth", Q::Real, [2.0, 0.0, 6.0]);

pub static SHAPE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Optimise Shape",
        family: Family::Shape,
        question: "map_ask_optimise_shape",
        command: "ana_case_shape",
        prompt: "prompt_ana_case_shape",
        held: Held::Must,
        restraints: |r| {
            matches!(
                r,
                Restraint::Clamp | Restraint::SurfaceSlider | Restraint::Directions { .. }
            )
        },
        loads: Some(loads_it),
        needs_load: Some((is_needed, "ana_missing_shape_load")),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "mass")),
            SensorKind::Form(Watched::new(ID, "softer")),
            SensorKind::Form(Watched::new(ID, "max_von_mises")),
            SensorKind::Form(Watched::new(ID, "tone")),
        ],
        first_sensors: 3,
        settings: |kind| match kind {
            StudyKind::Form(f) => f.stamp_with_later(LATER),
            _ => String::new(),
        },
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        choice(
            "goal",
            "f_ana_shape_goal",
            &GOALS,
            &[
                "ana_shape_stiffest",
                "ana_shape_lightest_soft",
                "ana_shape_lightest_stress",
                "ana_shape_highest_tone",
            ],
        ),
        Setting {
            when: |s| aims(s, 0) || aims(s, 3),
            ..number("volume", "f_ana_shape_volume", Q::Real, [30.0, 1.0, 95.0])
        },
        Setting {
            when: |s| aims(s, 1),
            ..number("times", "f_ana_shape_times", Q::Real, [2.0, 1.01, 100.0])
        },
        Setting {
            when: |s| aims(s, 2),
            ..number(
                "stress",
                "f_ana_shape_stress",
                Q::Pressure,
                [100.0, 1e-3, 1e5],
            )
        },
        Setting {
            when: |s| !aims(s, 3),
            ..choice(
                "cases",
                "f_ana_shape_cases",
                &["together", "sum", "worst"],
                &["ana_shape_together", "ana_shape_sum", "ana_shape_worst"],
            )
        },
        DEPTH,
        VOXEL,
        MEMBER,
        WIDEST,
        SAME_X,
        SAME_Y,
        SAME_Z,
        COPIES,
        COPIES_AXIS,
        COPIES_COUNT,
        FOLDED,
        PROCESS,
        TOOLS_FROM,
        ALONG,
        ROUNDS,
        SMOOTH,
    ],
    list: None,
    joints: false,
    loads: &[&KEEP],
    fields: &[],
    tables: &[
        TableForm {
            id: "cases",
            name: "f_ana_shape_table",
            columns: &[
                ("ana_col_shape_load", Q::Real),
                ("ana_col_shape_full", Q::Energy),
                ("ana_col_shape_voxels", Q::Energy),
                ("ana_col_shape_body", Q::Energy),
                ("ana_col_shape_stress", Q::Pressure),
            ],
            of_steps: true,
        },
        TableForm {
            id: "tones",
            name: "f_ana_shape_tones",
            columns: &[
                ("ana_col_shape_tone", Q::Real),
                ("ana_col_shape_tone_full", Q::Frequency),
                ("ana_col_shape_tone_voxels", Q::Frequency),
                ("ana_col_shape_tone_body", Q::Frequency),
            ],
            of_steps: true,
        },
    ],
    charts: &[ChartForm {
        id: "rounds",
        name: "f_ana_shape_chart",
        x: ("ana_axis_shape_round", Q::Real),
        y: ("ana_axis_shape_part", Q::Real),
        logarithmic: [false; 2],
    }],
    moves: Moves::Loaded,
    sized: true,
};

/// What pushes and pulls it, also through its own mass, and what it carries.
fn loads_it(l: &Load) -> bool {
    let own = matches!(l, Load::Acceleration(_) | Load::Rotation { .. });
    own || acts_on_faces(l) || l.is_form(CARRIED_MASS.id)
}

/// The engine says when these are too little for what is wanted.
fn is_needed(l: &Load) -> bool {
    loads_it(l) || l.is_form(KEEP.id)
}

pub(super) fn acts_on_faces(l: &Load) -> bool {
    matches!(
        l,
        Load::Pressure(_)
            | Load::DistributedForce(_)
            | Load::NormalForce(_)
            | Load::Remote { .. }
            | Load::Bearing(_)
            | Load::Liquid { .. }
    )
}

const GIVES: Gives = Gives {
    numbers: &[
        told("mass", "ana_shape_mass", "Mass of the Shape", Q::Mass),
        told("volume", "ana_shape_filled", "Material Left", Q::Real),
        told("softer", "ana_shape_softer", "Times as Soft", Q::Real),
        told(
            "max_von_mises",
            "ana_max_von_mises",
            "Largest von Mises",
            Q::Pressure,
        ),
        told(
            "tone",
            "ana_shape_lowest_tone",
            "Lowest Frequency",
            Q::Frequency,
        ),
        told(
            "tone_full",
            "ana_shape_full_tone",
            "Lowest Frequency of the Full Body",
            Q::Frequency,
        ),
        told("rounds", "ana_shape_rounds_run", "Rounds", Q::Real),
        told("voxel", "ana_shape_voxel_used", "Voxel", Q::Length),
    ],
    fields: &[Shown::VonMises, Shown::Displacement],
    step: Some(("ana_shape_step", Q::Real)),
};
