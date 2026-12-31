// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moisture and Swelling study in the window: its commands, words and icons.

use super::moisture::MoistureEngine;
use crate::analysis::MOISTURE;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &MOISTURE,
    engine: Engine::Own(&MoistureEngine),
    entries: None,
    create: |_| study(&MOISTURE),
    loads: &[|_| load(MOISTURE.loads[0]), |_| load(MOISTURE.loads[1])],
    group: "tb_ana_moisture",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_moisture", CASE),
        ("ana_wet_faces", WET),
        ("ana_moisture_values", VALUES),
    ],
};

/// A drop that goes into a block, which bulges.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.2, 0.86),
            (0.14, 0.66),
            (0.2, 0.46),
            (0.8, 0.46),
            (0.86, 0.66),
            (0.8, 0.86),
            (0.2, 0.86),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.5, 0.06),
            (0.4, 0.22),
            (0.44, 0.32),
            (0.56, 0.32),
            (0.6, 0.22),
            (0.5, 0.06),
        ],
    ),
    Stroke::Arrow(Accent, (0.5, 0.52), (0.5, 0.76)),
];

/// Drops on a face.
const WET: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.14, 0.8), (0.86, 0.8)]),
    Stroke::Circle(Accent, (0.28, 0.66), 0.09),
    Stroke::Circle(Accent, (0.52, 0.62), 0.13),
    Stroke::Circle(Accent, (0.76, 0.67), 0.08),
];

/// A block that is filled up to a line.
const VALUES: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.2, 0.16),
            (0.8, 0.16),
            (0.8, 0.84),
            (0.2, 0.84),
            (0.2, 0.16),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.2, 0.5),
            (0.35, 0.44),
            (0.5, 0.5),
            (0.65, 0.44),
            (0.8, 0.5),
        ],
    ),
    Stroke::Arrow(Accent, (0.5, 0.76), (0.5, 0.58)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_moisture", "Moisture and Swelling", ""),
    (
        "prompt_ana_case_moisture",
        "Say how long it stays wet, then OK",
        "",
    ),
    (
        "map_ask_moisture",
        "How much moisture does a part take up, and how does it swell?",
        "",
    ),
    ("tb_ana_moisture", "MOISTURE", ""),
    ("ana_wet_faces", "Wet Faces", ""),
    ("ana_moisture_values", "Moisture Values", ""),
    (
        "err_ana_no_moisture_case",
        "Add a Moisture and Swelling study first",
        "",
    ),
    ("ana_missing_wet_faces", "Wet Faces", ""),
    ("f_ana_moisture_end", "Until", ""),
    ("f_ana_moisture_steps", "Steps", ""),
    ("f_ana_moisture_pictures", "Moments with stresses", ""),
    ("f_ana_moisture_start", "Full at the start in %", ""),
    ("f_ana_wet_faces_full", "Full at the faces in %", ""),
    ("f_ana_moisture_spreads", "It spreads at (mm²/s)", ""),
    ("f_ana_moisture_measured_at", "Measured at", ""),
    (
        "f_ana_moisture_activation",
        "Activation energy in kJ/mol",
        "",
    ),
    (
        "f_ana_moisture_most",
        "The most it takes up, % of its weight",
        "",
    ),
    (
        "f_ana_moisture_swells",
        "Strain for each part of weight",
        "",
    ),
    ("ana_field_moisture", "Moisture in %", ""),
    ("f_ana_moisture_moment_table", "Over time", ""),
    ("f_ana_moisture_body_table", "At the end", ""),
    ("ana_col_moisture_stress", "Largest stress", ""),
    ("ana_col_moisture_moved", "Largest way", ""),
    ("ana_col_moisture_mean", "Moisture in %", ""),
    ("ana_col_moisture_part", "Full in %", ""),
    ("f_ana_moisture_chart", "Moisture taken up", ""),
    ("ana_axis_moisture_time", "Time", ""),
    ("ana_axis_moisture_share", "Moisture in %", ""),
    ("ana_moisture_taken", "Moisture at the end in %", ""),
    ("ana_moisture_stress", "Largest stress", ""),
    ("ana_moisture_moved", "Largest way", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/coupled/moisture.rs",
    "crates/kangal-cmd-analysis/src/forms/coupled/moisture.rs",
    "crates/kangal-analysis/src/coupled/moisture.rs",
    "crates/kangal-coupled/src/moisture.rs",
];
const ON_FACES: &str = "commands::analysis_supports::OnFaces (What::Load(Load::Form))";

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_moisture",
        summary: en("Adds a case that follows moisture into plastics and computes how they swell and what stresses that makes."),
        when: en("For parts of polyamide, glue joints, laminates and cast-in parts that stand in water or damp air: how long until they are soaked, how much they grow, and where they are strained."),
        steps: &[
            en("Give every body a material."),
            en("Click Moisture and Swelling, type how long, and click OK."),
            en("Click Moisture Values and pick a face of each body that takes moisture up."),
            en("Click Wet Faces and pick the faces that touch water or damp air."),
            en("Click Compute."),
        ],
        inputs: &[
            en("Until and Steps: the steps grow, since most changes at first."),
            en("Moments with stresses: at so many of the steps, evenly spread over them, the stresses are computed and shown."),
            en("Full at the start: 0 for a dry part; more for one that dries out."),
            en("Size of the elements: from the mesh of the study. They have straight edges; the ways inside them bend."),
        ],
        creates: en("Moisture and Swelling.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The temperature of the study decides how fast it goes, when the values have an activation energy. Bodies without Moisture Values, as metal, take nothing up but are strained along. The strain counts from the start. Take small elements at wet faces when the first hours count."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form); forms::coupled::moisture -> kangal_analysis::coupled::compute_moisture", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_wet_faces",
        summary: en("Keeps faces wet, or at the dampness of the air."),
        when: en("In a Moisture and Swelling study, for each surrounding."),
        steps: &[
            en("Click the faces."),
            en("Type how full the material gets there and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: of bodies that take moisture up."),
            en("Full at the faces: 100 in water. In damp air about its relative humidity; 0 dries the part."),
        ],
        creates: en("Wet Faces.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The air is taken to bring moisture as fast as the body takes it, which holds for all but thin films."),
        dev: dev(ON_FACES, FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_moisture_values",
        summary: en("Says how bodies take moisture up and swell."),
        when: en("In a Moisture and Swelling study, for each material."),
        steps: &[
            en("Click a face of each body."),
            en("Type the values and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: one of each body with these values."),
            en("It spreads at: the diffusivity, about 1e-6 mm²/s for dry plastics at room temperature."),
            en("Measured at, and Activation energy: it spreads faster when it is warm; 0 leaves it the same. 40 to 60 kJ/mol are usual."),
            en("The most it takes up: when it has lain in water for good."),
            en("Strain for each part of weight: 0.3 means that 1 % of moisture makes it longer by 0.3 %."),
        ],
        creates: en("Moisture Values.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Where two materials touch, both are equally full, and their moistures jump. The values that stand there first are an example, not a plastic."),
        dev: dev(ON_FACES, FILES, "Study::loads (Load::Form)"),
    },
];
