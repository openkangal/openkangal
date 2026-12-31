// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nonlinear Motion study in the window: its command, words, help and icon.

use super::MotionEngine;
use crate::analysis::NONLINEAR_MOTION;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &NONLINEAR_MOTION,
    engine: Engine::Mesh(&MotionEngine),
    entries: None,
    create: |_| study(&NONLINEAR_MOTION),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_nonlinear_motion", CASE)],
};

/// An arch, the way it snaps to the other side, and the swing after it.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.55), (0.29, 0.34), (0.5, 0.55)]),
    Stroke::Line(Accent, &[(0.08, 0.55), (0.29, 0.76), (0.5, 0.55)]),
    Stroke::Arrow(Accent, (0.29, 0.1), (0.29, 0.3)),
    Stroke::Line(
        Plain,
        &[
            (0.58, 0.55),
            (0.65, 0.3),
            (0.72, 0.55),
            (0.78, 0.74),
            (0.84, 0.55),
            (0.88, 0.45),
            (0.92, 0.55),
        ],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_nonlinear_motion", "Nonlinear Motion", ""),
    (
        "prompt_ana_case_nonlinear_motion",
        "Say how long the motion is followed and how it begins, then OK",
        "",
    ),
    (
        "map_ask_nonlinear_motion",
        "How does a part swing, snap through or yield in the course of time?",
        "",
    ),
    ("f_ana_motion_length", "How long", ""),
    ("f_ana_motion_start", "Begins", ""),
    ("ana_motion_from_rest", "At rest without load", ""),
    ("ana_motion_from_loaded", "At rest under the loads", ""),
    ("f_ana_motion_loads", "Loads", ""),
    ("ana_motion_loads_stay", "Act all the time", ""),
    ("ana_motion_loads_off", "Are gone at once", ""),
    ("ana_motion_loads_table", "By a table over time", ""),
    ("f_ana_motion_supports", "Supports that move", ""),
    ("ana_motion_supports_stay", "Stay as at the start", ""),
    ("ana_motion_supports_table", "By a table over time", ""),
    ("f_ana_motion_speed_x", "Speed at the start along X", ""),
    ("f_ana_motion_speed_y", "Speed at the start along Y", ""),
    ("f_ana_motion_speed_z", "Speed at the start along Z", ""),
    ("f_ana_motion_large", "Large displacements", ""),
    ("f_ana_motion_yields", "Metals yield", ""),
    (
        "f_ana_motion_damping",
        "Damping against the speed (1/s)",
        "",
    ),
    (
        "f_ana_motion_longest",
        "Longest step (0: a twentieth of the time)",
        "",
    ),
    (
        "f_ana_motion_error",
        "Error of one step (thousandths of the way)",
        "",
    ),
    (
        "f_ana_motion_calming",
        "Calming of the shortest vibrations (%, 0 to 33)",
        "",
    ),
    ("f_ana_motion_record", "Follow", ""),
    ("ana_motion_farthest", "The place that goes farthest", ""),
    ("ana_motion_point", "A point", ""),
    ("f_ana_motion_at_x", "Point X", ""),
    ("f_ana_motion_at_y", "Point Y", ""),
    ("f_ana_motion_at_z", "Point Z", ""),
    ("f_ana_motion_kept", "States kept for pictures", ""),
    (
        "f_ana_course_motion_loads",
        "Loads: seconds and times the case (0 0; 0.002 1; 0.01 1)",
        "",
    ),
    ("f_ana_course_motion_loads_chart", "Loads over the time", ""),
    ("f_ana_course_motion_loads_from", "Loads over time from", ""),
    (
        "f_ana_course_motion_supports",
        "Supports: seconds and times their way (0 0; 0.01 1)",
        "",
    ),
    (
        "f_ana_course_motion_supports_chart",
        "Supports over the time",
        "",
    ),
    (
        "f_ana_course_motion_supports_from",
        "Supports over time from",
        "",
    ),
    ("f_ana_motion_moments", "States kept", ""),
    ("ana_col_motion_way", "Largest displacement", ""),
    ("ana_col_motion_stress", "Largest von Mises", ""),
    ("ana_col_motion_plastic", "Plastic strain, %", ""),
    ("f_ana_motion_way", "Way of the place followed", ""),
    ("f_ana_motion_speeds", "Speed of the place followed", ""),
    ("f_ana_motion_energy", "Energies", ""),
    ("ana_axis_motion_way", "Displacement", ""),
    ("ana_axis_motion_speed", "Speed", ""),
    ("ana_axis_motion_energy", "Energy", ""),
    ("ana_motion_plastic", "Largest plastic strain, %", ""),
    ("ana_motion_fastest", "Largest speed", ""),
    (
        "ana_motion_energy_off",
        "Energy the steps lost or made, %",
        "",
    ),
    ("ana_motion_steps", "Steps", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/nonlinear_motion.rs",
    "crates/kangal-cmd-analysis/src/forms/nonlinear_motion/mod.rs",
    "crates/kangal-analysis/src/structure/nonlinear/motion.rs",
    "crates/kangal-fe/src/nonlinear/motion/mod.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_nonlinear_motion",
    summary: en("Adds a case that follows bodies step by step in time while they swing, snap through, turn far and yield."),
    when: en("For events of some milliseconds and longer that a vibration study cannot take because the part turns far, snaps or yields: a load that comes suddenly, a part let go, a flexible arm, a lid that snaps. Blows and drops, where faces meet, are for Impact and Drop; swings that stay small are faster in Motion over Time."),
    steps: &[
        en("Click Nonlinear Motion and say how long the motion is followed. A tenth of the slowest swing is a good longest step."),
        en("Choose how it begins: without load, or at rest under the loads, which are then gone at once, stay, or follow a table. Give a speed for a body that is thrown."),
        en("Hold and load the bodies as in a static case, and click Compute."),
        en("In Results look at the energies first: when they do not add up, make the error of a step smaller. Then play the states."),
    ],
    inputs: &[
        en("How long, in seconds. Loads by a table: seconds and how many times the loads of the case act, straight between two rows; two rows at one time are a jump. The table acts on all loads together."),
        en("Supports that move: a restraint with a displacement takes it by a table that begins where the start left it."),
        en("Large displacements: balance on the shape as it is at the time; needed for whatever turns or snaps. Metals yield: along the stress-strain curve of the material, or at its yield strength."),
        en("Damping: a force against the speed, times the mass. Calming takes energy from vibrations too short for the mesh; 0 takes none."),
        en("Error of one step: 1 is usual; 0.1 for a swing through a large angle. The first step is found by itself."),
        en("Follow: the place that goes farthest, at the states kept, or a point, at every step."),
    ],
    creates: en("Nonlinear Motion.n with its restraints, loads, solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("Bodies may be bonded or slide on each other. A Closed Room full of gas or liquid presses by the volume that is left; when the loads are gone at once, it stays full. Faces that can part, bolts, springs, welds and connectors are refused by name, so a blow cannot be computed here by mistake. The largest stress is that of the states kept: keep more of them for a short peak."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, NONLINEAR_MOTION); forms::nonlinear_motion -> kangal_analysis::structure::nonlinear::motion::compute_motion_on", FILES, "Analysis::studies (analysis::Study)"),
}];
