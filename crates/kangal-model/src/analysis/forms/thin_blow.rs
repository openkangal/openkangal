// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin Part Blow study: sheet metal, tubes and covers that hit a wall or are
//! struck by a block, and fold (docs/design/walls-in-a-blow.md).

use super::particles::{count, number};
use super::thin::{WALLS, WALL_THICKNESS};
use super::thin_bodies::TAKEN;
use super::{
    always, sought, ChartForm, ListForm, Moves, Setting, Settings, StudyForm, TableForm, Takes,
};
use super::{FieldId, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows};
use crate::analysis::{Restraint, SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property, StudyKind as Needing};

const ID: &str = "thin_blow";

fn yields(s: &Settings) -> bool {
    s.is_on("yields")
}

fn is_block(s: &Settings) -> bool {
    s.chosen("hits") == "block"
}

/// A part of the direction.
const fn way(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Real, [usual, -1.0, 1.0])
}

const fn chart(
    id: &'static str,
    name: &'static str,
    x: (&'static str, Q),
    y: (&'static str, Q),
) -> ChartForm {
    ChartForm {
        id,
        name,
        x,
        y,
        logarithmic: [false; 2],
    }
}

const TIME: (&str, Q) = ("ana_axis_time", Q::Time);

/// What each body is taken as.
const BODIES: ListForm = ListForm {
    key: "f_ana_tblow_bodies",
    settings: &[Setting {
        id: "taken",
        key: "f_ana_thin_taken",
        takes: Takes::Choice {
            ids: &["wall", "bar", "rope", "solid"],
            keys: &[
                "ana_thin_as_wall",
                "ana_thin_as_bar",
                "ana_frame_as_rope",
                "ana_thin_as_solid",
            ],
            usual: 0,
        },
        when: always,
    }],
};

pub static THIN_BLOW: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Thin Part Blow",
        family: Family::Structure,
        question: "map_ask_thin_blow",
        command: "ana_case_thin_blow",
        prompt: "prompt_ana_case_thin_blow",
        basis: Basis::Own,
        // What flies is free; what a block strikes may be.
        held: Held::CanFloat,
        restraints: Restraint::holds_both_ways,
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |kind| {
            let own = kind.form().filter(|f| yields(&f.settings));
            // A special law takes the place of the curve; without a curve it yields
            // at its strength; that it is stronger at speed is told; rubber is refused.
            own.map(|_| {
                let own = Needs::of(Needing::Plastic).refine(Property::SpecialLaw);
                own.refine(Property::YieldStrength)
                    .refine(Property::FastFlow)
                    .refine(Property::Rubber)
            })
        },
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "largest_force")),
            SensorKind::Form(Watched::new(ID, "taken")),
            SensorKind::Form(Watched::new(ID, "mean_force")),
            SensorKind::Form(Watched::new(ID, "way")),
        ],
        first_sensors: 2,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "hits",
            key: "f_ana_tblow_hits",
            takes: Takes::Choice {
                ids: &["wall", "block"],
                keys: &["ana_tblow_wall", "ana_tblow_block"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "mass",
            key: "f_ana_tblow_mass",
            takes: Takes::Number {
                quantity: Q::Mass,
                usual: 100.0,
                least: 1e-6,
                most: 1e7,
            },
            when: is_block,
        },
        number(
            "speed",
            "f_ana_tblow_speed",
            Q::Velocity,
            [5000.0, 1e-3, 1e6],
        ),
        way("way_x", "f_ana_tblow_x", 0.0),
        way("way_y", "f_ana_tblow_y", 0.0),
        way("way_z", "f_ana_tblow_z", -1.0),
        number("time", "f_ana_tblow_time", Q::Time, [0.005, 1e-7, 1.0]),
        Setting {
            id: "yields",
            key: "f_ana_far_yields",
            takes: Takes::Switch(true),
            when: always,
        },
        Setting {
            when: yields,
            ..count("points", "f_ana_far_points", [5, 3, 9])
        },
        number("friction", "f_ana_tblow_friction", Q::Real, [0.2, 0.0, 2.0]),
        count("pictures", "f_ana_tblow_pictures", [30, 2, 400]),
    ],
    list: Some(BODIES),
    joints: false,
    loads: &[],
    // The thickness is a field of the Thin Part study.
    fields: &[],
    tables: &[
        TableForm {
            id: "moments",
            name: "f_ana_tblow_moments",
            columns: &[
                ("ana_col_time", Q::Time),
                ("ana_col_far_way", Q::Length),
                ("ana_col_far_stress", Q::Pressure),
                ("ana_col_far_plastic", Q::Real),
            ],
            of_steps: true,
        },
        WALLS,
        TAKEN,
    ],
    charts: &[
        chart(
            "force",
            "f_ana_tblow_force",
            TIME,
            ("ana_axis_tblow_force", Q::Force),
        ),
        chart(
            "over_way",
            "f_ana_tblow_over_way",
            ("ana_axis_tblow_way", Q::Length),
            ("ana_axis_tblow_force", Q::Force),
        ),
        chart(
            "energy",
            "f_ana_tblow_energy",
            TIME,
            ("ana_axis_tblow_energy", Q::Energy),
        ),
    ],
    moves: Moves::TrueSize,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "largest_force",
            "ana_tblow_largest_force",
            "Largest Force",
            Q::Force,
        ),
        told("mean_force", "ana_tblow_mean_force", "Mean Force", Q::Force),
        told("taken", "ana_tblow_taken", "Energy Taken Up", Q::Energy),
        told("way", "ana_tblow_way", "Way of the Block", Q::Length),
        sought::DISPLACEMENT,
        sought::VON_MISES,
        // Percent.
        told(
            "plastic_strain",
            "ana_far_plastic",
            "Largest Plastic Strain",
            Q::Real,
        ),
        // Percent.
        told("energy_off", "ana_tblow_off", "Energy Missing", Q::Real),
    ],
    fields: &[
        Shown::Displacement,
        Shown::VonMises,
        Shown::PrincipalMax,
        Shown::PrincipalMin,
        Shown::PlasticStrain,
        Shown::Form(FieldId(&WALL_THICKNESS)),
    ],
    step: Some(("ana_moment", Q::Time)),
};
