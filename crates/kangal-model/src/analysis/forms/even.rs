// SPDX-License-Identifier: AGPL-3.0-or-later
//! Even Out Stress: faces of a body that move until the stress along them is
//! even (docs/design/even-out-stress.md).

use super::shape::{acts_on_faces, choice, length, number, switch};
use super::{ChartForm, LoadForm, Moves, Setting, StudyForm, Symbol, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Family, Held, Kind, Shows};
use crate::analysis::{FacesNeeded, Restraint, SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "even_out_stress";

pub(super) static MOVES: LoadForm = LoadForm {
    id: "moving_faces",
    base: "Moving Faces",
    command: "ana_moving_faces",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_even_case",
};

pub static EVEN: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Even Out Stress",
        family: Family::Shape,
        question: "map_ask_even_out_stress",
        command: "ana_case_even",
        prompt: "prompt_ana_case_even",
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
        first_sensors: 2,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        choice(
            "aim",
            "f_ana_even_aim",
            &["even", "stress"],
            &["ana_even_volume", "ana_even_stress"],
        ),
        Setting {
            when: |s| s.chosen("aim") == "stress",
            ..number(
                "stress",
                "f_ana_even_stress",
                Q::Pressure,
                [100.0, 1e-3, 1e5],
            )
        },
        length("outwards", "f_ana_even_outwards", 2.0),
        length("inwards", "f_ana_even_inwards", 2.0),
        length("radius", "f_ana_even_radius", 0.0),
        choice(
            "cases",
            "f_ana_even_cases",
            &["together", "each"],
            &["ana_even_together", "ana_even_each"],
        ),
        length("voxel", "f_ana_even_voxel", 0.0),
        Setting {
            takes: Takes::Count {
                usual: 30,
                least: 3,
                most: 300,
            },
            ..switch("rounds", "f_ana_even_rounds", false)
        },
    ],
    list: None,
    joints: false,
    loads: &[&MOVES],
    fields: &[],
    tables: &[],
    charts: &[ChartForm {
        id: "rounds",
        name: "f_ana_even_chart",
        x: ("ana_axis_even_round", Q::Real),
        y: ("ana_axis_even_stress", Q::Pressure),
        logarithmic: [false; 2],
    }],
    moves: Moves::Loaded,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
        told(
            "after",
            "ana_even_after",
            "Largest Stress After",
            Q::Pressure,
        ),
        told(
            "before",
            "ana_even_before",
            "Largest Stress Before",
            Q::Pressure,
        ),
        told("mean", "ana_even_mean", "Mean Stress After", Q::Pressure),
        told("moved", "ana_even_moved", "Farthest Moved", Q::Length),
        told("added", "ana_even_added", "Material Added", Q::Real),
        told("mass", "ana_even_mass", "Mass of the Shape", Q::Mass),
        told("voxel", "ana_even_voxel_used", "Voxel", Q::Length),
    ],
    fields: &[Shown::VonMises, Shown::Displacement],
    step: Some(("ana_even_step", Q::Real)),
};
