// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bent Light Path study: light over mirrors, through prisms and off ruled
//! gratings that stand anywhere in space.

use super::{choice, count, number, table};
use super::{LIGHT_ANGLE, LIGHT_FINISH, LIGHT_GLASS, LIGHT_IN, LIGHT_STOP};
use crate::analysis::forms::FieldId;
use crate::analysis::forms::{LoadForm, Moves, Setting, StudyForm, Symbol, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "light_bent";
const DEGREE: f64 = std::f64::consts::PI / 180.0;
/// A little less than upright: along the face no light goes in.
const STEEP: f64 = 89.0 * DEGREE;

/// Fine lines cut into faces, all equally far apart.
pub static RULED_LINES: LoadForm = LoadForm {
    id: "ruled_lines",
    base: "Ruled Lines",
    command: "ana_ruled_lines",
    faces: FacesNeeded::Some,
    settings: &[
        // In a mm.
        number("lines", "f_ana_ruled_lines", Q::Real, [600.0, 0.001, 1e5]),
        number("order", "f_ana_ruled_order", Q::Real, [1.0, -100.0, 100.0]),
        number(
            "turned",
            "f_ana_ruled_turned",
            Q::Angle,
            [0.0, -180.0 * DEGREE, 180.0 * DEGREE],
        ),
    ],
    idle_without: &["order"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_light_bent",
};

/// A mirror that swings or turns and moves the beam.
pub static TURNING_MIRROR: LoadForm = LoadForm {
    id: "turning_mirror",
    base: "Turning Mirror",
    command: "ana_turning_mirror",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "from",
            "f_ana_mirror_from",
            Q::Angle,
            [-10.0 * DEGREE, -STEEP, STEEP],
        ),
        number(
            "to",
            "f_ana_mirror_to",
            Q::Angle,
            [10.0 * DEGREE, -STEEP, STEEP],
        ),
        count("steps", "f_ana_mirror_steps", [11, 2, 200]),
        choice(
            "about",
            "f_ana_mirror_about",
            &["x", "y", "z"],
            &["ana_mirror_x", "ana_mirror_y", "ana_mirror_z"],
        ),
        number("behind", "f_ana_mirror_behind", Q::Length, [0.0, -1e5, 1e5]),
        // mm for a radian; 0: no law is asked for.
        number("law", "f_ana_mirror_law", Q::Length, [0.0, 0.0, 1e6]),
    ],
    idle_without: &["from", "to"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_light_bent",
};

pub static LIGHT_BENT: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Bent Light Path",
        family: Family::Light,
        question: "map_ask_light_bent",
        command: "ana_case_light_bent",
        prompt: "prompt_ana_case_light_bent",
        basis: Basis::Own,
        loads: Some(|l| {
            let own = [
                RULED_LINES.id,
                TURNING_MIRROR.id,
                LIGHT_IN.id,
                LIGHT_STOP.id,
                LIGHT_GLASS.id,
                LIGHT_FINISH.id,
            ];
            own.iter().any(|id| l.is_form(id))
        }),
        needs_load: Some((|l| l.is_form(LIGHT_IN.id), "ana_missing_light_in")),
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "beam_turned")),
            SensorKind::Form(Watched::new(ID, "focus_near")),
            SensorKind::Form(Watched::new(ID, "focus_apart")),
            SensorKind::Form(Watched::new(ID, "spot")),
            SensorKind::Form(Watched::new(ID, "passes")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        // nm.
        number(
            "main",
            "f_ana_light_main",
            Q::Real,
            [587.56, 150.0, 15_000.0],
        ),
        number(
            "lean_up",
            "f_ana_bent_lean_up",
            Q::Angle,
            [0.0, -STEEP, STEEP],
        ),
        number(
            "lean_side",
            "f_ana_bent_lean_side",
            Q::Angle,
            [0.0, -STEEP, STEEP],
        ),
        choice(
            "plane",
            "f_ana_light_plane",
            &["best", "given"],
            &["ana_light_plane_best", "ana_light_plane_given"],
        ),
        Setting {
            when: |s| s.chosen("plane") == "given",
            ..number("behind", "f_ana_bent_behind", Q::Length, [100.0, 0.0, 1e6])
        },
        count("rings", "f_ana_light_rings", [8, 2, 40]),
        count("rays", "f_ana_light_rays", [7, 0, 41]),
        count("ghosts", "f_ana_bent_ghosts", [10, 0, 100]),
    ],
    list: None,
    joints: false,
    loads: &[
        &RULED_LINES,
        &TURNING_MIRROR,
        &LIGHT_IN,
        &LIGHT_STOP,
        &LIGHT_GLASS,
        &LIGHT_FINISH,
    ],
    // The angle at the faces is a field of Light Path.
    fields: &[],
    tables: &[
        table(
            "faces",
            "f_ana_bent_faces",
            &[
                ("ana_col_surface", Q::Real),
                ("ana_col_light_does", Q::Real),
                ("ana_col_light_angle", Q::Angle),
                ("ana_col_glass_behind", Q::Real),
                ("ana_col_index", Q::Real),
                ("ana_col_to_next", Q::Length),
                // Percent.
                ("ana_col_light_left", Q::Real),
            ],
        ),
        table(
            "spots",
            "f_ana_light_spots",
            &[
                ("ana_col_light_from", Q::Real),
                ("ana_col_place_level", Q::Length),
                ("ana_col_place_upright", Q::Length),
                ("ana_col_spot", Q::Length),
                ("ana_col_farthest", Q::Length),
                ("ana_col_through", Q::Real),
            ],
        ),
        table(
            "swings",
            "f_ana_bent_swings",
            &[
                ("ana_col_swing", Q::Real),
                ("ana_col_leaves_level", Q::Real),
                ("ana_col_leaves_upright", Q::Real),
                ("ana_col_light_phase", Q::Angle),
            ],
        ),
        table(
            "ghosts",
            "f_ana_bent_ghost_table",
            &[
                ("ana_col_ghost_late", Q::Real),
                ("ana_col_ghost_early", Q::Real),
                ("ana_col_ghost_share", Q::Real),
                ("ana_col_ghost_focus", Q::Length),
                ("ana_col_ghost_bright", Q::Real),
            ],
        ),
        table(
            "turns",
            "f_ana_bent_turns",
            &[
                ("ana_col_mirror_angle", Q::Angle),
                ("ana_col_beam_turned", Q::Angle),
                ("ana_col_place_level", Q::Length),
                ("ana_col_place_upright", Q::Length),
                ("ana_col_off_law", Q::Length),
                ("ana_col_spot", Q::Length),
            ],
        ),
    ],
    charts: &[],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("beam_turned", "ana_bent_turned", "Beam Turned by", Q::Angle),
        told("way", "ana_bent_way", "Index Times Length", Q::Length),
        told(
            "focus_near",
            "ana_bent_focus_near",
            "First Focus Behind the Last Face",
            Q::Length,
        ),
        told(
            "focus_far",
            "ana_bent_focus_far",
            "Second Focus Behind the Last Face",
            Q::Length,
        ),
        told(
            "focus_apart",
            "ana_bent_focus_apart",
            "The Two Foci Apart",
            Q::Length,
        ),
        told(
            "focal_long",
            "ana_bent_focal_long",
            "Longer Focal Length",
            Q::Length,
        ),
        told(
            "focal_short",
            "ana_bent_focal_short",
            "Shorter Focal Length",
            Q::Length,
        ),
        told("picture", "ana_bent_picture", "Picture Turned by", Q::Angle),
        told(
            "plane",
            "ana_bent_plane",
            "Looked at Behind the Last Face",
            Q::Length,
        ),
        told("spot", "ana_bent_spot", "Spot Radius", Q::Length),
        // Percent.
        told("passes", "ana_bent_passes", "Light Through, %", Q::Real),
        told(
            "astray",
            "ana_bent_astray",
            "Rays on Other Ways, %",
            Q::Real,
        ),
    ],
    fields: &[Shown::Form(FieldId(&LIGHT_ANGLE))],
    step: None,
};
