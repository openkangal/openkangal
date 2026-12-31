// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lighting study: lamps in and around bodies, how bright it gets on each
//! face, what comes out and in which colour.

use super::{
    count, number, LIGHT_EYE, LIGHT_FINISH, LIGHT_GLASS, LIGHT_PLANE, LIGHT_SKY, LIGHT_SOURCE,
};
use crate::analysis::forms::{
    always, ChartForm, FieldForm, FieldId, Moves, Setting, StudyForm, TableForm, Takes, Watched,
    PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{Load, SensorKind, Shown, StudyKind};
use crate::units::Quantity as Q;

const ID: &str = "lighting";

/// The light that falls on the faces from outside their bodies.
pub static LIGHT_ON_FACES: FieldForm = FieldForm {
    id: "light_on_faces",
    name: "ana_light_on_faces",
    quantity: Q::Illuminance,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

/// How bright the faces look by the matt light they throw back, cd/m².
pub static LIGHT_SEEN: FieldForm = FieldForm {
    id: "light_seen",
    name: "ana_light_seen",
    quantity: Q::Real,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

/// Settings that came after files were saved.
const LATER: &[&str] = &["wanted", "most"];

fn shines(l: &Load) -> bool {
    l.is_form(LIGHT_SOURCE.id) || l.is_form(LIGHT_SKY.id)
}

/// Its likely error, percent of the value.
pub static LIGHT_ERROR: FieldForm = FieldForm {
    id: "light_error",
    name: "ana_light_error",
    quantity: Q::Real,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

pub static LIGHTING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Lighting",
        family: Family::Light,
        question: "map_ask_lighting",
        command: "ana_case_lighting",
        prompt: "prompt_ana_case_lighting",
        basis: Basis::Own,
        loads: Some(|l| {
            let own = LIGHTING.loads.iter();
            own.copied().any(|form| l.is_form(form.id))
        }),
        needs_load: Some((shines, "ana_missing_light_source")),
        has_values: |_| true,
        settings: |k| match k {
            StudyKind::Form(f) => f.stamp_with_later(LATER),
            _ => String::new(),
        },
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "efficiency")),
            SensorKind::Form(Watched::new(ID, "brightest")),
            SensorKind::Form(Watched::new(ID, "leaves")),
            SensorKind::Form(Watched::new(ID, "peak_intensity")),
            SensorKind::Form(Watched::new(ID, "colour_kelvin")),
            SensorKind::Form(Watched::new(ID, "plane_mean")),
            SensorKind::Form(Watched::new(ID, "plane_evenness")),
            SensorKind::Form(Watched::new(ID, "glare")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        // Thousands.
        count("rays", "f_ana_lighting_rays", [500, 1, 1_000_000]),
        // Percent; 0: the rays are those above.
        number("wanted", "f_ana_lighting_wanted", Q::Real, [0.0, 0.0, 50.0]),
        Setting {
            when: |s| s.get("wanted") > 0.0,
            ..count("most", "f_ana_lighting_most", [10_000, 1, 1_000_000])
        },
        // 0: chosen by the size of the bodies.
        number("cell", "f_ana_lighting_cell", Q::Length, [0.0, 0.0, 1e5]),
        Setting {
            id: "axis",
            key: "f_ana_lighting_axis",
            takes: Takes::Choice {
                ids: &["source", "x", "y", "z", "minus_x", "minus_y", "minus_z"],
                keys: &[
                    "ana_lighting_axis_source",
                    "ana_lighting_axis_x",
                    "ana_lighting_axis_y",
                    "ana_lighting_axis_z",
                    "ana_lighting_axis_minus_x",
                    "ana_lighting_axis_minus_y",
                    "ana_lighting_axis_minus_z",
                ],
                usual: 0,
            },
            when: always,
        },
        number(
            "reflects",
            "f_ana_lighting_rest",
            Q::Real,
            [0.0, 0.0, 100.0],
        ),
        count("shown", "f_ana_lighting_shown", [60, 0, 500]),
        count("seed", "f_ana_lighting_seed", [1, 0, 1_000_000]),
    ],
    list: None,
    joints: false,
    loads: &[
        &LIGHT_SOURCE,
        &LIGHT_GLASS,
        &LIGHT_FINISH,
        &LIGHT_SKY,
        &LIGHT_PLANE,
        &LIGHT_EYE,
    ],
    fields: &[&LIGHT_ON_FACES, &LIGHT_ERROR, &LIGHT_SEEN],
    tables: &[
        TableForm {
            id: "planes",
            name: "f_ana_lighting_planes",
            columns: &[
                ("ana_col_plane", Q::Real),
                ("ana_col_mean_lux", Q::Illuminance),
                ("ana_col_error", Q::Illuminance),
                ("ana_col_least_lux", Q::Illuminance),
                ("ana_col_most_lux", Q::Illuminance),
                ("ana_col_evenness", Q::Real),
                ("ana_col_least_over_most", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "lamps",
            name: "f_ana_lighting_lamps",
            columns: &[
                ("ana_col_plane", Q::Real),
                ("ana_col_lamp", Q::Real),
                ("ana_col_mean_lux", Q::Illuminance),
            ],
            of_steps: false,
        },
        TableForm {
            id: "eyes",
            name: "f_ana_lighting_eyes",
            columns: &[
                ("ana_col_eye", Q::Real),
                ("ana_col_eye_lux", Q::Illuminance),
                ("ana_col_eye_background", Q::Real),
                ("ana_col_eye_brightest", Q::Real),
                ("ana_col_eye_glaring", Q::Real),
                ("ana_col_eye_unified", Q::Real),
                ("ana_col_eye_daylight", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "faces",
            name: "f_ana_lighting_faces",
            columns: &[
                ("ana_col_body", Q::Real),
                ("ana_col_face", Q::Real),
                ("ana_col_light_on", Q::LuminousFlux),
                ("ana_col_error", Q::LuminousFlux),
                ("ana_col_mean_lux", Q::Illuminance),
                ("ana_col_evenness", Q::Real),
                ("ana_col_chart_x", Q::Real),
                ("ana_col_chart_y", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "bodies",
            name: "f_ana_lighting_bodies",
            columns: &[
                ("ana_col_body", Q::Real),
                ("ana_col_light_kept", Q::LuminousFlux),
                ("ana_col_heat_kept", Q::Power),
            ],
            of_steps: false,
        },
    ],
    charts: &[ChartForm {
        id: "intensity",
        name: "f_ana_lighting_intensity_chart",
        x: ("ana_axis_from_axis", Q::Angle),
        y: ("ana_axis_intensity", Q::LuminousIntensity),
        logarithmic: [false; 2],
    }],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "efficiency",
            "ana_lighting_efficiency",
            "Light Efficiency",
            Q::Real,
        ),
        told("sent", "ana_lighting_sent", "Light Sent", Q::LuminousFlux),
        told(
            "leaves",
            "ana_lighting_leaves",
            "Light Leaving",
            Q::LuminousFlux,
        ),
        told(
            "leaves_error",
            "ana_lighting_leaves_error",
            "Error of Light Leaving",
            Q::LuminousFlux,
        ),
        told(
            "lost",
            "ana_lighting_lost",
            "Light Given Up",
            Q::LuminousFlux,
        ),
        told(
            "brightest",
            "ana_lighting_brightest",
            "Brightest Place",
            Q::Illuminance,
        ),
        told(
            "peak_intensity",
            "ana_lighting_peak",
            "Peak Intensity",
            Q::LuminousIntensity,
        ),
        told(
            "beam_angle",
            "ana_lighting_beam_angle",
            "Beam Angle",
            Q::Angle,
        ),
        told("colour_x", "ana_lighting_colour_x", "Colour x", Q::Real),
        told("colour_y", "ana_lighting_colour_y", "Colour y", Q::Real),
        told(
            "colour_kelvin",
            "ana_lighting_colour_kelvin",
            "Colour Temperature",
            Q::Temperature,
        ),
        told(
            "plane_mean",
            "ana_lighting_plane_mean",
            "Mean Light on the Work Plane",
            Q::Illuminance,
        ),
        told(
            "plane_evenness",
            "ana_lighting_plane_evenness",
            "Evenness on the Work Plane",
            Q::Real,
        ),
        told("glare", "ana_lighting_glare", "Glare (UGR)", Q::Real),
    ],
    fields: &[
        Shown::Form(FieldId(&LIGHT_ON_FACES)),
        Shown::Form(FieldId(&LIGHT_ERROR)),
        Shown::Form(FieldId(&LIGHT_SEEN)),
    ],
    step: None,
};
