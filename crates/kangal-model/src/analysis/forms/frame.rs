// SPDX-License-Identifier: AGPL-3.0-or-later
//! Frame study: bars and pipes drawn as solids and computed as beams
//! (docs/design/frame-case.md).

use super::end_hinge::END_HINGE;
use super::frame_bodies::BODIES;
use super::in_ground::{self, GROUND};
use super::sea_waves::SEA_WAVES;
use super::{always, bent_far, sought, ChartForm, Moves, Setting, StudyForm, TableForm, Takes};
use super::{Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows};
use crate::analysis::{Restraint, SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property};

const ID: &str = "frame";

pub static FRAME: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Frame",
        family: Family::Structure,
        question: "map_ask_frame",
        command: "ana_case_frame",
        prompt: "prompt_ana_case_frame",
        basis: Basis::Own,
        held: Held::CanFloat,
        restraints: Restraint::holds_both_ways,
        loads: Some(|l| {
            let own = [END_HINGE.id, GROUND.id, SEA_WAVES.id];
            l.is_of_structure() || own.into_iter().any(|id| l.is_form(id))
        }),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |_| Some(Needs::reading(&[Property::YieldStrength])),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::MaxDisplacement,
            SensorKind::MaxVonMises,
            SensorKind::Form(Watched::new(ID, "lowest_frequency")),
            SensorKind::Form(Watched::new(ID, "load_factor")),
            SensorKind::Mass,
        ],
        first_sensors: 2,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        sought::SEEKS,
        sought::MODES,
        sought::FACTORS,
        Setting {
            id: "flat_ends",
            key: "f_ana_flat_ends",
            takes: Takes::Choice {
                ids: &["nowhere", "clamped", "all"],
                keys: &["ana_flat_nowhere", "ana_flat_clamped", "ana_flat_all"],
                usual: 1,
            },
            when: always,
        },
        bent_far::FAR,
        bent_far::LARGEST,
        in_ground::PIPES,
        in_ground::CORNERS,
        in_ground::RADIUS,
        in_ground::OPEN,
        in_ground::STIFFENED,
    ],
    list: Some(BODIES),
    joints: false,
    loads: &[&END_HINGE, &GROUND, &SEA_WAVES],
    fields: &[],
    tables: &[
        sought::MODE_TABLE,
        sought::FACTOR_TABLE,
        TableForm {
            id: "bars",
            name: "f_ana_frame_bars",
            columns: &[
                ("ana_col_bar", Q::Real),
                ("ana_col_bar_place", Q::Length),
                ("ana_col_bar_tension", Q::Force),
                ("ana_col_bar_moment", Q::Moment),
                ("ana_col_bar_torque", Q::Moment),
                ("ana_col_bar_stress", Q::Pressure),
            ],
            of_steps: false,
        },
        in_ground::BENDS,
        in_ground::IN_GROUND,
        sought::REACTIONS,
        bent_far::STEPS,
        bent_far::ROPES,
        TableForm {
            id: "sections",
            name: "f_ana_frame_sections",
            columns: &[
                ("ana_col_bar", Q::Real),
                ("ana_col_bar_length", Q::Length),
                ("ana_col_section_area", Q::Area),
                // mm⁴.
                ("ana_col_section_first", Q::Real),
                ("ana_col_section_second", Q::Real),
                ("ana_col_section_twist", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "stress",
            name: "f_ana_frame_stress",
            x: ("ana_axis_bar", Q::Length),
            y: ("ana_col_bar_stress", Q::Pressure),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "moment",
            name: "f_ana_frame_moment",
            x: ("ana_axis_bar", Q::Length),
            y: ("ana_col_bar_moment", Q::Moment),
            logarithmic: [false; 2],
        },
        bent_far::PATH,
    ],
    moves: Moves::Loaded,
    // Beams need no mesh.
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        sought::DISPLACEMENT,
        sought::VON_MISES,
        sought::FREQUENCY,
        sought::FACTOR,
        told("mass", "ana_mass", "Mass", Q::Mass),
        bent_far::REACHED,
        bent_far::GIVES_WAY,
    ],
    fields: &[Shown::Displacement, Shown::VonMises, Shown::PrincipalMax],
    step: Some(("ana_shape", Q::Real)),
};
