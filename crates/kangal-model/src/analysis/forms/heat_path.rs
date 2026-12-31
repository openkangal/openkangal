// SPDX-License-Identifier: AGPL-3.0-or-later
//! Optimise Heat Path: where in a body the material should stay so that heat
//! finds its way out (docs/design/optimise-shape.md, "Heat").

use super::shape::{number, KEEP};
use super::shape::{
    ALONG, COPIES, COPIES_AXIS, COPIES_COUNT, DEPTH, FOLDED, MEMBER, PROCESS, ROUNDS, SAME_X,
    SAME_Y, SAME_Z, SMOOTH, TOOLS_FROM, VOXEL, WIDEST,
};
use super::{ChartForm, Moves, StudyForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Family, Kind, Shows};
use crate::analysis::{Load, SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property, ROOM_TEMPERATURE};

const ID: &str = "optimise_heat_path";

/// Films and radiation are not among them: their faces would move with the
/// shape.
fn carries_heat(l: &Load) -> bool {
    matches!(
        l,
        Load::FixedTemperature(_) | Load::HeatFlow(_) | Load::HeatFlux(_) | Load::HeatSource(_)
    )
}

fn is_cold(l: &Load) -> bool {
    matches!(l, Load::FixedTemperature(_))
}

pub static HEAT_PATH: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Optimise Heat Path",
        family: Family::Shape,
        question: "map_ask_heat_path",
        command: "ana_case_heat_path",
        prompt: "prompt_ana_case_heat_path",
        loads: Some(carries_heat),
        needs_load: Some((is_cold, "ana_missing_heat_path_cold")),
        has_values: |m| m.density > 0.0 && m.full_data().conductivity_at(ROOM_TEMPERATURE).is_ok(),
        needing: |_| Some(Needs::reading(&[Property::Conductivity])),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "mass")),
            SensorKind::Form(Watched::new(ID, "hottest")),
            SensorKind::Form(Watched::new(ID, "warmer")),
        ],
        first_sensors: 3,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        number("volume", "f_ana_shape_volume", Q::Real, [30.0, 1.0, 95.0]),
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
    tables: &[],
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

const GIVES: Gives = Gives {
    numbers: &[
        told("mass", "ana_shape_mass", "Mass of the Shape", Q::Mass),
        told("volume", "ana_shape_filled", "Material Left", Q::Real),
        told(
            "hottest",
            "ana_heat_path_hottest",
            "Hottest Place",
            Q::Temperature,
        ),
        told(
            "hottest_full",
            "ana_heat_path_hottest_full",
            "Hottest Place of the Full Body",
            Q::Temperature,
        ),
        told("warmer", "ana_heat_path_warmer", "Times as Warm", Q::Real),
        told("rounds", "ana_shape_rounds_run", "Rounds", Q::Real),
        told("voxel", "ana_shape_voxel_used", "Voxel", Q::Length),
    ],
    fields: &[Shown::Temperature],
    step: None,
};
