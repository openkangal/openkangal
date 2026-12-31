// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheel Vibration study in the window: its commands, words, help and icons.

use super::WheelEngine;
use crate::analysis::WHEEL;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &WHEEL,
    engine: Engine::Mesh(&WheelEngine),
    entries: None,
    create: |_| study(&WHEEL),
    loads: &[|_| load(WHEEL.loads[0])],
    group: "tb_ana_bladed_wheel",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_bladed_wheel", CASE), ("ana_sector_cuts", CUTS)],
};

/// A hub with five blades and the wave of its rim.
const CASE: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.17),
    Stroke::Line(Accent, &[(0.5, 0.33), (0.44, 0.2), (0.5, 0.06)]),
    Stroke::Line(Accent, &[(0.66, 0.45), (0.77, 0.35), (0.92, 0.36)]),
    Stroke::Line(Accent, &[(0.6, 0.64), (0.73, 0.71), (0.76, 0.86)]),
    Stroke::Line(Accent, &[(0.4, 0.64), (0.36, 0.78), (0.24, 0.86)]),
    Stroke::Line(Accent, &[(0.34, 0.45), (0.2, 0.47), (0.08, 0.36)]),
];

/// A sector with its two cuts marked.
const CUTS: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.36, 0.62), (0.5, 0.57), (0.64, 0.62)]),
    Stroke::Line(
        Plain,
        &[
            (0.14, 0.24),
            (0.32, 0.15),
            (0.5, 0.12),
            (0.68, 0.15),
            (0.86, 0.24),
        ],
    ),
    Stroke::Line(Accent, &[(0.36, 0.62), (0.14, 0.24)]),
    Stroke::Line(Accent, &[(0.64, 0.62), (0.86, 0.24)]),
    Stroke::Dot(Plain, (0.5, 0.88), 0.05),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_bladed_wheel", "Wheel Vibration", ""),
    (
        "prompt_ana_case_bladed_wheel",
        "Say how many equal sectors the wheel has and how fast it turns, then OK",
        "",
    ),
    (
        "map_ask_bladed_wheel",
        "How does a wheel of equal sectors stand the turning, and what shakes it?",
        "",
    ),
    ("tb_ana_bladed_wheel", "BLADED WHEEL", ""),
    ("ana_sector_cuts", "Sector Cuts", ""),
    (
        "ana_missing_cuts",
        "the cut faces of the sector (Sector Cuts)",
        "",
    ),
    (
        "err_ana_no_wheel_case",
        "Add a Wheel Vibration study first",
        "",
    ),
    ("f_ana_wheel_sectors", "Sectors of the whole wheel", ""),
    ("f_ana_wheel_axis", "Axis through the origin", ""),
    ("f_ana_wheel_speed", "Running speed (0: at rest)", ""),
    ("f_ana_wheel_speeds", "Speeds computed up to it", ""),
    ("f_ana_wheel_modes", "Motions for each number of waves", ""),
    ("f_ana_wheel_waves", "Waves around the wheel, up to", ""),
    (
        "f_ana_wheel_order",
        "Disturbances a turn (0: not known)",
        "",
    ),
    ("ana_wheel_lowest", "Lowest frequency", ""),
    ("ana_wheel_nearest", "Nearest resonance", ""),
    ("ana_wheel_safety", "Safety factor, hot", ""),
    ("f_ana_wheel_mode_table", "Motions", ""),
    ("ana_col_waves", "Waves", ""),
    ("ana_col_mode_number", "Number", ""),
    ("ana_col_wheel_frequency", "Frequency", ""),
    ("ana_col_runs", "Runs", ""),
    ("ana_col_order_speed", "Shaken at", ""),
    ("f_ana_wheel_chart", "Frequencies over the speed", ""),
    ("ana_axis_wheel_speed", "Speed", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/wheel.rs",
    "crates/kangal-cmd-analysis/src/forms/wheel/mod.rs",
    "crates/kangal-analysis/src/structure/wheel.rs",
    "crates/kangal-fe/src/loaded/wheel.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_bladed_wheel",
        summary: en("Adds a case that computes a whole wheel of equal sectors on one of them: its stress while it turns and its motions."),
        when: en("For compressors, turbines, fans and pump wheels. One sector takes a small part of the time of the whole wheel, and the motions come sorted by the waves around it."),
        steps: &[
            en("Draw one sector of the wheel: one blade with its piece of the hub."),
            en("Click Wheel Vibration, type the number of sectors and the running speed, and click OK."),
            en("Click Sector Cuts and pick the faces the sector was cut out along, on both sides."),
            en("Hold the bore with a restraint, for example Directions around its face, and click Compute."),
        ],
        inputs: &[
            en("Sectors of the whole wheel: as many as it has equal pieces."),
            en("Axis through the origin: X, Y or Z of the part."),
            en("Running speed: the pull of the turning strains and stiffens the wheel; 0: at rest."),
            en("Speeds computed up to it: from 2 on the frequencies are drawn over the speed, each speed being computed anew."),
            en("Motions for each number of waves: the lowest ones."),
            en("Waves around the wheel, up to: at most half the number of sectors can be told apart."),
            en("Disturbances a turn: for example the number of guide vanes before the wheel. It says which motions they shake and at which speed."),
            en("Temperatures from: a study of heat on the same sector, whose temperatures strain the wheel at every speed, also at rest. Stiffness and strength at the temperature of the place, below it, makes hot metal softer and weaker, and Results tell the smallest safety factor against yielding."),
        ],
        creates: en("Wheel Vibration.n with its restraints, loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Restraints and loads are the same on every sector. The speed of a resonance uses the frequency at the running speed; near it that is exact. The picture shows one sector."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, WHEEL); forms::wheel -> kangal_analysis::structure::{compute_wheel_on, compute_wheel_modes_on}", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_sector_cuts",
        summary: en("Marks the faces a sector was cut out of its wheel along."),
        when: en("In every Wheel Vibration, Wheel Response and Wheel Strength study: there the next sectors go on."),
        steps: &[en("Click the cut faces on both sides of the sector and click OK.")],
        inputs: &[
            en("Case: which bladed wheel case it goes into; asked for only when there are several."),
            en("Faces: all of both sides; which side is which is found from the axis."),
        ],
        creates: en("Sector Cuts.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("A turn by one sector must bring one side onto the other. The cuts may be curved. The top and bottom of the sector are no cuts."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
