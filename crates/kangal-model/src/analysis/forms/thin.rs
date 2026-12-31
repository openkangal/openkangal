// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin Part study: sheet metal, covers and housings computed on the middle of
//! their walls (docs/design/thin-part-case.md).

use super::chosen_wall::CHOSEN_WALL;
use super::stream_rows::number;
use super::{
    always, bent_far, sought, FieldForm, Moves, Setting, Settings, StudyForm, TableForm, Takes,
};
use super::{FieldId, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows};
use crate::analysis::{Restraint, SensorKind, Shown, StudyKind};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property, StudyKind as Needing};

const ID: &str = "thin_part";
/// Asked for since later than the others.
const LATER: &[&str] = &["gap", "every", "bends"];

/// How thick the wall under a place is.
pub static WALL_THICKNESS: FieldForm = FieldForm {
    id: "wall_thickness",
    name: "ana_wall_thickness",
    quantity: Q::Length,
    is_size: true,
    is_directed: false,
    small_is_bad: true,
};

/// Of walls of plies: the factor on the loads at which the weakest one there
/// gives way.
pub static PLY_RESERVE: FieldForm = FieldForm {
    id: "ply_reserve",
    name: "ana_ply_reserve",
    quantity: Q::Real,
    is_size: true,
    is_directed: false,
    small_is_bad: true,
};

/// The walls found in each body.
pub(super) const WALLS: TableForm = TableForm {
    id: "walls",
    name: "f_ana_thin_walls",
    columns: &[
        ("ana_col_thin_body", Q::Real),
        ("ana_col_thinnest", Q::Length),
        ("ana_col_thickest", Q::Length),
        ("ana_col_thin_elements", Q::Real),
        ("ana_col_thin_volume", Q::Real),
    ],
    of_steps: false,
};

fn of_plies(s: &Settings) -> bool {
    s.chosen("walls") == "layup"
}

fn can_yield(s: &Settings) -> bool {
    bent_far::is_far(s) && !of_plies(s)
}

fn yields(s: &Settings) -> bool {
    can_yield(s) && s.is_on("yields")
}

fn can_fold(s: &Settings) -> bool {
    bent_far::is_far(s) && !yields(s)
}

fn judges_plies(s: &Settings) -> bool {
    of_plies(s) && s.chosen("seeks") == "stresses"
}

/// mm.
const fn of_winding(id: &'static str, key: &'static str, usual: f64) -> Setting {
    Setting {
        when: |s| of_plies(s) && s.is_on("wound"),
        ..super::room::number(id, key, Q::Length, [usual, 1e-3, 1e6])
    }
}

pub static THIN: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Thin Part",
        family: Family::Structure,
        question: "map_ask_thin_part",
        command: "ana_case_thin_part",
        prompt: "prompt_ana_case_thin_part",
        basis: Basis::Own,
        // Frequencies of a free part are allowed; the others say what lacks.
        held: Held::CanFloat,
        restraints: Restraint::holds_both_ways,
        loads: Some(|l| l.is_of_structure() || l.is_form(CHOSEN_WALL.id)),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |kind| {
            let own = match kind.form().is_some_and(|f| yields(&f.settings)) {
                // A special law takes the place of the curve; rubber stays elastic.
                true => Needs::of(Needing::Plastic)
                    .refine(Property::SpecialLaw)
                    .refine(Property::Rubber),
                false => Needs::default(),
            };
            // Its stresses are judged by it, and without a curve it yields there.
            Some(own.refine(Property::YieldStrength))
        },
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::MaxDisplacement,
            SensorKind::MaxVonMises,
            SensorKind::Form(Watched::new(ID, "lowest_frequency")),
            SensorKind::Form(Watched::new(ID, "load_factor")),
            SensorKind::Form(Watched::new(ID, "ply_reserve")),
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
        sought::SEEKS,
        sought::MODES,
        sought::FACTORS,
        Setting {
            id: "cells",
            key: "f_ana_thin_cells",
            takes: Takes::Choice {
                ids: &["quads", "triangles"],
                keys: &["ana_thin_quads", "ana_thin_triangles"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "walls",
            key: "f_ana_thin_made_of",
            takes: Takes::Choice {
                ids: &["part", "layup"],
                keys: &["ana_thin_of_material", "ana_thin_of_layup"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "draped",
            key: "f_ana_thin_draped",
            takes: Takes::Switch(true),
            when: |s| of_plies(s) && !s.is_on("wound"),
        },
        Setting {
            id: "wound",
            key: "f_ana_thin_wound",
            takes: Takes::Switch(false),
            when: of_plies,
        },
        of_winding("opening", "f_ana_thin_opening", 20.0),
        of_winding("band", "f_ana_thin_band", 10.0),
        Setting {
            id: "criterion",
            key: "f_ana_thin_criterion",
            takes: Takes::Choice {
                ids: &[
                    "puck",
                    "hashin",
                    "tsai_wu",
                    "tsai_hill",
                    "stress",
                    "strain",
                    "larc03",
                    "larc03_held",
                ],
                keys: &[
                    "ana_plies_puck",
                    "ana_plies_hashin",
                    "ana_plies_tsai_wu",
                    "ana_plies_tsai_hill",
                    "ana_plies_stress",
                    "ana_plies_strain",
                    "ana_plies_larc03",
                    "ana_plies_larc03_held",
                ],
                usual: 0,
            },
            when: judges_plies,
        },
        Setting {
            id: "warmer",
            key: "f_ana_thin_warmer",
            takes: Takes::Number {
                quantity: Q::Real,
                usual: 0.0,
                least: -300.0,
                most: 300.0,
            },
            when: judges_plies,
        },
        Setting {
            id: "every",
            key: "f_ana_thin_every",
            takes: Takes::Switch(false),
            when: judges_plies,
        },
        Setting {
            id: "bends",
            key: "f_ana_thin_bends",
            takes: Takes::Switch(false),
            when: |s| !of_plies(s),
        },
        // Between bodies that are bonded over a gap.
        number("gap", "f_ana_thin_gap", Q::Length, [0.0, 0.0, 1e3]),
        bent_far::FAR,
        bent_far::LARGEST,
        Setting {
            id: "yields",
            key: "f_ana_far_yields",
            takes: Takes::Switch(false),
            when: can_yield,
        },
        Setting {
            id: "points",
            key: "f_ana_far_points",
            takes: Takes::Count {
                usual: 5,
                least: 3,
                most: 9,
            },
            when: yields,
        },
        Setting {
            id: "cloth",
            key: "f_ana_far_cloth",
            takes: Takes::Switch(false),
            when: can_fold,
        },
    ],
    list: Some(super::thin_bodies::BODIES),
    joints: false,
    loads: &[&CHOSEN_WALL],
    fields: &[&WALL_THICKNESS, &PLY_RESERVE],
    tables: &[
        sought::MODE_TABLE,
        sought::FACTOR_TABLE,
        sought::REACTIONS,
        bent_far::STEPS,
        super::thin_bodies::TAKEN,
        super::thin_bodies::BARS,
        WALLS,
        TableForm {
            id: "plies",
            name: "f_ana_thin_plies",
            columns: &[
                ("ana_col_thin_body", Q::Real),
                ("ana_col_ply", Q::Real),
                ("ana_ply_reserve", Q::Real),
                ("ana_col_ply_by", Q::Real),
                ("ana_col_at_x", Q::Length),
                ("ana_col_at_y", Q::Length),
                ("ana_col_at_z", Q::Length),
            ],
            of_steps: false,
        },
        TableForm {
            id: "criteria",
            name: "f_ana_thin_criteria",
            columns: &[
                ("ana_col_thin_body", Q::Real),
                ("ana_col_criterion", Q::Real),
                ("ana_ply_reserve", Q::Real),
                ("ana_col_ply", Q::Real),
                ("ana_col_ply_by", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[bent_far::PATH],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        sought::DISPLACEMENT,
        sought::VON_MISES,
        sought::FREQUENCY,
        sought::FACTOR,
        told("mass", "ana_mass", "Mass", Q::Mass),
        told(
            "ply_reserve",
            "ana_ply_reserve",
            "Reserve of the Plies",
            Q::Real,
        ),
        // Percent.
        told(
            "plastic_strain",
            "ana_far_plastic",
            "Largest Plastic Strain",
            Q::Real,
        ),
        bent_far::REACHED,
        bent_far::GIVES_WAY,
        // Percent.
        told("error", "ana_error", "Error of the Stresses", Q::Real),
    ],
    fields: &[
        Shown::Displacement,
        Shown::VonMises,
        Shown::PrincipalMax,
        Shown::PrincipalMin,
        Shown::PlasticStrain,
        Shown::Form(FieldId(&WALL_THICKNESS)),
        Shown::Form(FieldId(&PLY_RESERVE)),
    ],
    step: Some(("ana_shape", Q::Real)),
};
