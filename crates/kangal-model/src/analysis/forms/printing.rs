// SPDX-License-Identifier: AGPL-3.0-or-later
//! Printing study: a part built layer by layer on a plate and cut off it: how
//! it warps, which stresses stay in it and where it gets too hot
//! (docs/design/additive.md).

use super::{always, FieldForm, FieldId, LoadForm, Moves, Setting, StudyForm, Symbol};
use super::{Settings, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown, StudyKind};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property, StudyKind as Needing};

const ID: &str = "printing";
/// What a study of an older file did not ask for.
const LATER: &[&str] = &[
    "shines",
    "heat_pulls",
    "cut",
    "oven",
    "powder",
    "most_yield",
];
/// 0 °C in K.
const ZERO: f64 = 273.15;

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

const fn switch(id: &'static str, key: &'static str) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(true),
        when: always,
    }
}

fn is_turned(s: &Settings) -> bool {
    s.chosen("up") == "turned"
}

fn is_typed(s: &Settings) -> bool {
    s.chosen("given") == "strain"
}

fn has_tracks(s: &Settings) -> bool {
    s.chosen("given") == "tracks"
}

/// Only a strain that was found with cubes of a known size has one.
fn is_found(s: &Settings) -> bool {
    (is_typed(s) || has_tracks(s)) && s.get("found_cell") > 0.0
}

fn is_cut_in_order(s: &Settings) -> bool {
    s.chosen("cut") != "at_once"
}

fn is_cut_through(s: &Settings) -> bool {
    is_cut_in_order(s) && s.chosen("blade") != "everywhere"
}

fn has_oven(s: &Settings) -> bool {
    s.chosen("oven") != "none"
}

fn is_held_hot(s: &Settings) -> bool {
    s.chosen("oven") == "held"
}

fn is_held(s: &Settings) -> bool {
    s.is_on("supports")
}

fn has_rounds(s: &Settings) -> bool {
    s.is_on("rounds")
}

fn is_warm(s: &Settings) -> bool {
    s.is_on("warm")
}

/// Faces on the plate along which the part is not cut off.
static KEPT: LoadForm = LoadForm {
    id: "printing_kept",
    base: "Kept on Plate",
    command: "ana_printing_kept",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_printing_case",
};

/// Faces that must come out right when the part is bent against its warping.
static FITS: LoadForm = LoadForm {
    id: "printing_fits",
    base: "Faces That Fit",
    command: "ana_printing_fits",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_printing_case",
};

/// Any face of a body that was drawn as a support of the others.
static DRAWN: LoadForm = LoadForm {
    id: "printing_supports",
    base: "Drawn Supports",
    command: "ana_printing_supports",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_printing_case",
};

/// How the shape to print is moved from the wanted one.
pub static PRINT_BEND: FieldForm = FieldForm {
    id: "printing_bend",
    name: "ana_printing_bend",
    quantity: Q::Length,
    is_size: true,
    is_directed: true,
    small_is_bad: false,
};

/// How warm a place still is when the layer after its own begins.
static WARMTH: FieldForm = FieldForm {
    id: "printing_warmth",
    name: "ana_printing_warmth",
    quantity: Q::Temperature,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

/// How far a place has yielded while it was built and cut off.
pub static PRINT_YIELDED: FieldForm = FieldForm {
    id: "printing_yielded",
    name: "ana_printing_yielded",
    quantity: Q::Real,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

pub static PRINTING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Printing",
        family: Family::Structure,
        question: "map_ask_printing",
        command: "ana_case_printing",
        prompt: "prompt_ana_case_printing",
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |_| {
            let warm = Needs::of(Needing::ThermalTransient);
            let all = [
                Property::Expansion,
                Property::YieldStrength,
                Property::BreakingStrain,
                Property::CreepRate,
            ];
            Some(all.into_iter().fold(warm, Needs::refine))
        },
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "warp")),
            SensorKind::Form(Watched::new(ID, "residual")),
            SensorKind::Form(Watched::new(ID, "left")),
            SensorKind::Form(Watched::new(ID, "hottest")),
            SensorKind::Form(Watched::new(ID, "rise")),
            SensorKind::Form(Watched::new(ID, "yielded")),
            SensorKind::Form(Watched::new(ID, "time")),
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
        Setting {
            id: "up",
            key: "f_ana_printing_up",
            takes: Takes::Choice {
                ids: &["z", "-z", "x", "-x", "y", "-y", "turned"],
                keys: &[
                    "ana_printing_z",
                    "ana_printing_minus_z",
                    "ana_printing_x",
                    "ana_printing_minus_x",
                    "ana_printing_y",
                    "ana_printing_minus_y",
                    "ana_printing_turned",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: is_turned,
            ..number("lean", "f_ana_printing_lean", Q::Angle, [0.0, 0.0, 3.2])
        },
        Setting {
            when: is_turned,
            ..number("round", "f_ana_printing_round", Q::Angle, [0.0, -6.3, 6.3])
        },
        number("cell", "f_ana_printing_cell", Q::Length, [0.0, 0.0, 1e3]),
        Setting {
            id: "given",
            key: "f_ana_printing_given",
            takes: Takes::Choice {
                ids: &["strain", "cooling", "tracks"],
                keys: &[
                    "ana_printing_strain",
                    "ana_printing_cooling",
                    "ana_printing_tracks",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: is_typed,
            ..number(
                "along_x",
                "f_ana_printing_along_x",
                Q::Real,
                [0.01, -0.2, 0.2],
            )
        },
        Setting {
            when: is_typed,
            ..number(
                "along_y",
                "f_ana_printing_along_y",
                Q::Real,
                [0.01, -0.2, 0.2],
            )
        },
        Setting {
            when: has_tracks,
            ..number(
                "along_track",
                "f_ana_printing_along_track",
                Q::Real,
                [0.01, -0.2, 0.2],
            )
        },
        Setting {
            when: has_tracks,
            ..number(
                "across_track",
                "f_ana_printing_across_track",
                Q::Real,
                [0.01, -0.2, 0.2],
            )
        },
        Setting {
            when: has_tracks,
            ..number(
                "first_track",
                "f_ana_printing_first_track",
                Q::Angle,
                [0.0, -6.3, 6.3],
            )
        },
        // 67 degrees: the way of the tracks comes back late.
        Setting {
            when: has_tracks,
            ..number(
                "turn",
                "f_ana_printing_turn",
                Q::Angle,
                [67.0 * std::f64::consts::PI / 180.0, -6.3, 6.3],
            )
        },
        // The side of the cubes, and so the height of a computed layer, the
        // strain was found with. 0: not known.
        Setting {
            when: is_found,
            ..number(
                "found_cell",
                "f_ana_printing_found_cell",
                Q::Length,
                [0.0, 0.0, 1e3],
            )
        },
        Setting {
            when: |s| s.chosen("given") == "cooling",
            ..number(
                "firm",
                "f_ana_printing_firm",
                Q::Temperature,
                [ZERO + 105.0, 1.0, 5000.0],
            )
        },
        switch("yields", "f_ana_printing_yields"),
        switch("supports", "f_ana_printing_supports"),
        Setting {
            when: is_held,
            ..number(
                "overhang",
                "f_ana_printing_overhang",
                Q::Angle,
                [std::f64::consts::FRAC_PI_4, 0.02, 1.55],
            )
        },
        Setting {
            when: is_held,
            ..number("share", "f_ana_printing_share", Q::Real, [0.2, 0.01, 1.0])
        },
        number(
            "layer",
            "f_ana_printing_layer",
            Q::Length,
            [0.03, 0.001, 10.0],
        ),
        number("speed", "f_ana_printing_speed", Q::Real, [6.0, 0.001, 1e5]),
        number("pause", "f_ana_printing_pause", Q::Time, [10.0, 0.0, 1e5]),
        number(
            "room",
            "f_ana_printing_room",
            Q::Temperature,
            [ZERO + 20.0, 1.0, 3000.0],
        ),
        switch("warm", "f_ana_printing_warm"),
        Setting {
            when: is_warm,
            ..number("power", "f_ana_printing_power", Q::Power, [80.0, 0.0, 1e5])
        },
        Setting {
            when: is_warm,
            ..number(
                "plate",
                "f_ana_printing_plate",
                Q::Temperature,
                [ZERO + 80.0, 1.0, 3000.0],
            )
        },
        Setting {
            when: is_warm,
            ..number(
                "film",
                "f_ana_printing_film",
                Q::HeatTransfer,
                [12.7, 0.0, 1e5],
            )
        },
        // The emissivity of the free sides.
        Setting {
            when: is_warm,
            ..number("shines", "f_ana_printing_shines", Q::Real, [0.0, 0.0, 1.0])
        },
        Setting {
            when: is_warm,
            ..number(
                "limit",
                "f_ana_printing_limit",
                Q::Temperature,
                [ZERO + 400.0, 1.0, 5000.0],
            )
        },
        // The warmth of the build goes into the stresses.
        Setting {
            when: is_warm,
            takes: Takes::Switch(false),
            ..switch("heat_pulls", "f_ana_printing_heat_pulls")
        },
        Setting {
            id: "cut",
            key: "f_ana_printing_cut",
            takes: Takes::Choice {
                ids: &["at_once", "supports_first", "plate_first"],
                keys: &[
                    "ana_printing_cut_at_once",
                    "ana_printing_cut_supports",
                    "ana_printing_cut_plate",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "blade",
            key: "f_ana_printing_blade",
            takes: Takes::Choice {
                ids: &["x", "-x", "y", "-y", "everywhere"],
                keys: &[
                    "ana_printing_blade_x",
                    "ana_printing_blade_minus_x",
                    "ana_printing_blade_y",
                    "ana_printing_blade_minus_y",
                    "ana_printing_blade_everywhere",
                ],
                usual: 0,
            },
            when: is_cut_in_order,
        },
        Setting {
            id: "cuts",
            key: "f_ana_printing_cuts",
            takes: Takes::Count {
                usual: 8,
                least: 2,
                most: 60,
            },
            when: is_cut_through,
        },
        Setting {
            id: "oven",
            key: "f_ana_printing_oven",
            takes: Takes::Choice {
                ids: &["none", "held", "table"],
                keys: &[
                    "ana_printing_oven_none",
                    "ana_printing_oven_held",
                    "ana_printing_oven_table",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: is_held_hot,
            ..number(
                "oven_warmth",
                "f_ana_printing_oven_warmth",
                Q::Temperature,
                [ZERO + 600.0, 1.0, 5000.0],
            )
        },
        Setting {
            when: is_held_hot,
            ..number(
                "oven_time",
                "f_ana_printing_oven_time",
                Q::Time,
                [7200.0, 1.0, 1e8],
            )
        },
        Setting {
            id: "oven_when",
            key: "f_ana_printing_oven_when",
            takes: Takes::Choice {
                ids: &["before", "after"],
                keys: &["ana_printing_oven_before", "ana_printing_oven_after"],
                usual: 0,
            },
            when: has_oven,
        },
        // How much of the powder is solid: how thick it lies for a layer.
        number("powder", "f_ana_printing_powder", Q::Real, [0.6, 0.05, 1.0]),
        // 0: the breaking strain of the material.
        Setting {
            when: |s| s.is_on("yields"),
            ..number(
                "most_yield",
                "f_ana_printing_most_yield",
                Q::Real,
                [0.0, 0.0, 10.0],
            )
        },
        Setting {
            id: "pictures",
            key: "f_ana_printing_pictures",
            takes: Takes::Count {
                usual: 4,
                least: 0,
                most: 40,
            },
            when: always,
        },
        Setting {
            takes: Takes::Switch(false),
            ..switch("rounds", "f_ana_printing_rounds")
        },
        // 0: a tenth of a cube.
        Setting {
            when: has_rounds,
            ..number(
                "rounds_limit",
                "f_ana_printing_rounds_limit",
                Q::Length,
                [0.0, 0.0, 1e3],
            )
        },
        Setting {
            id: "rounds_most",
            key: "f_ana_printing_rounds_most",
            takes: Takes::Count {
                usual: 5,
                least: 1,
                most: 30,
            },
            when: has_rounds,
        },
        Setting {
            when: has_rounds,
            ..number(
                "rounds_factor",
                "f_ana_printing_rounds_factor",
                Q::Real,
                [1.0, 0.1, 1.9],
            )
        },
        number("rate", "f_ana_printing_rate", Q::Real, [0.0, 0.0, 1e6]),
        number("price", "f_ana_printing_price", Q::Real, [0.0, 0.0, 1e6]),
    ],
    list: None,
    joints: false,
    loads: &[&KEPT, &FITS, &DRAWN],
    fields: &[&WARMTH, &PRINT_BEND, &PRINT_YIELDED],
    tables: &[TableForm {
        id: "build",
        name: "f_ana_printing_build",
        columns: &[
            ("ana_rep_name", Q::Real),
            ("ana_col_printing_height", Q::Length),
            ("ana_col_printing_moved", Q::Length),
            ("ana_col_printing_stress", Q::Pressure),
        ],
        of_steps: true,
    }],
    charts: &[
        super::ChartForm {
            id: "warmth",
            name: "f_ana_printing_warmth_chart",
            x: ("ana_col_printing_height", Q::Length),
            y: ("ana_axis_printing_warmth", Q::Temperature),
            logarithmic: [false; 2],
        },
        super::ChartForm {
            id: "rises",
            name: "f_ana_printing_rises_chart",
            x: ("ana_col_printing_height", Q::Length),
            y: ("ana_axis_printing_rise", Q::Real),
            logarithmic: [false; 2],
        },
        super::ChartForm {
            id: "rounds",
            name: "f_ana_printing_rounds_chart",
            x: ("ana_axis_printing_round", Q::Real),
            y: ("ana_axis_printing_left", Q::Length),
            logarithmic: [false, true],
        },
    ],
    moves: Moves::Loaded,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("warp", "ana_printing_warp", "Largest Warping", Q::Length),
        told(
            "residual",
            "ana_printing_residual",
            "Largest Residual Stress",
            Q::Pressure,
        ),
        told(
            "on_plate",
            "ana_printing_on_plate",
            "Largest Stress on the Plate",
            Q::Pressure,
        ),
        told(
            "hottest",
            "ana_printing_hottest",
            "Hottest Place",
            Q::Temperature,
        ),
        told("rise", "ana_printing_rise", "Rise over the Powder", Q::Real),
        told(
            "yielded",
            "ana_printing_most_yielded",
            "Largest Plastic Strain",
            Q::Real,
        ),
        told("time", "ana_printing_time", "Printing Time", Q::Time),
        told("mass", "ana_printing_mass", "Printed Mass", Q::Mass),
        told(
            "support",
            "ana_printing_support",
            "Support Material",
            Q::Volume,
        ),
        told("left", "ana_printing_left", "Left after Bending", Q::Length),
        told("cost", "ana_printing_cost", "Printing Cost", Q::Real),
    ],
    fields: &[
        Shown::Displacement,
        Shown::VonMises,
        Shown::Form(FieldId(&WARMTH)),
        Shown::Form(FieldId(&PRINT_BEND)),
        Shown::Form(FieldId(&PRINT_YIELDED)),
    ],
    step: Some(("ana_col_printing_height", Q::Length)),
};
