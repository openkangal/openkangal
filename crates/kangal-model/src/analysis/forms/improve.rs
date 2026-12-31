// SPDX-License-Identifier: AGPL-3.0-or-later
//! Improve Shape: faces of a body that move step by step along the changes of a
//! result until it is better (docs/design/improve-shape.md).

use super::even::MOVES;
use super::shape::{acts_on_faces, choice, length, number, switch};
use super::{ChartForm, Moves, Setting, StudyForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Family, Held, Kind, Shows};
use crate::analysis::{Restraint, SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "improve_shape";

pub static IMPROVE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Improve Shape",
        family: Family::Shape,
        question: "map_ask_improve_shape",
        command: "ana_case_improve",
        prompt: "prompt_ana_case_improve",
        held: Held::Must,
        restraints: |r| {
            matches!(
                r,
                Restraint::Clamp | Restraint::SurfaceSlider | Restraint::Directions { .. }
            )
        },
        loads: Some(acts_on_faces),
        needs_load: Some((acts_on_faces, "ana_missing_even_load")),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "after")),
            SensorKind::Form(Watched::new(ID, "before")),
            SensorKind::Form(Watched::new(ID, "mass")),
        ],
        first_sensors: 3,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        choice(
            "result",
            "f_ana_improve_result",
            &["stress", "compliance", "displacement"],
            &[
                "ana_adjoint_stress",
                "ana_adjoint_compliance",
                "ana_adjoint_displacement",
            ],
        ),
        choice(
            "aim",
            "f_ana_improve_aim",
            &["smaller", "lighter"],
            &["ana_improve_smaller", "ana_improve_lighter"],
        ),
        Setting {
            when: |s| s.chosen("aim") == "smaller",
            ..number(
                "volume",
                "f_ana_improve_volume",
                Q::Real,
                [100.0, 10.0, 300.0],
            )
        },
        // 0: as it is now.
        Setting {
            when: |s| s.chosen("aim") == "lighter",
            ..number("most", "f_ana_improve_most", Q::Real, [0.0, 0.0, 1e12])
        },
        length("outwards", "f_ana_even_outwards", 2.0),
        length("inwards", "f_ana_even_inwards", 2.0),
        length("wall", "f_ana_improve_wall", 1.0),
        length("radius", "f_ana_improve_radius", 0.0),
        length("voxel", "f_ana_improve_voxel", 0.0),
        Setting {
            takes: Takes::Count {
                usual: 15,
                least: 1,
                most: 200,
            },
            ..switch("rounds", "f_ana_improve_rounds", false)
        },
    ],
    list: None,
    joints: false,
    loads: &[&MOVES],
    fields: &[],
    tables: &[],
    charts: &[ChartForm {
        id: "rounds",
        name: "f_ana_improve_chart",
        x: ("ana_axis_improve_round", Q::Real),
        y: ("ana_axis_improve_part", Q::Real),
        logarithmic: [false; 2],
    }],
    moves: Moves::Loaded,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("after", "ana_improve_after", "Result After", Q::Real),
        told("before", "ana_improve_before", "Result Before", Q::Real),
        told("mass", "ana_even_mass", "Mass of the Shape", Q::Mass),
        told("added", "ana_even_added", "Material Added", Q::Real),
        told("moved", "ana_even_moved", "Farthest Moved", Q::Length),
        told("voxel", "ana_even_voxel_used", "Voxel", Q::Length),
    ],
    fields: &[Shown::VonMises, Shown::Displacement],
    step: None,
};
