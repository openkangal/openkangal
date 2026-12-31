// SPDX-License-Identifier: AGPL-3.0-or-later
//! Settling Ground study in the window: its commands, words and icons.

use super::settling::SettlingEngine;
use crate::analysis::SETTLING;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &SETTLING,
    engine: Engine::Own(&SettlingEngine),
    entries: None,
    create: |_| study(&SETTLING),
    loads: &[|_| load(SETTLING.loads[0]), |_| load(SETTLING.loads[1])],
    group: "tb_ana_settling",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_settling", CASE),
        ("ana_drained_faces", DRAINED),
        ("ana_wet_ground", VALUES),
    ],
};

/// A load on ground that has gone down under it.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.08, 0.44),
            (0.28, 0.46),
            (0.36, 0.58),
            (0.64, 0.58),
            (0.72, 0.46),
            (0.92, 0.44),
        ],
    ),
    Stroke::Arrow(Accent, (0.5, 0.12), (0.5, 0.52)),
    Stroke::Line(Accent, &[(0.2, 0.74), (0.3, 0.7), (0.4, 0.74), (0.5, 0.7)]),
    Stroke::Line(
        Accent,
        &[(0.5, 0.86), (0.6, 0.82), (0.7, 0.86), (0.8, 0.82)],
    ),
];

/// Water that goes out of a face.
const DRAINED: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.14, 0.7), (0.86, 0.7)]),
    Stroke::Arrow(Accent, (0.3, 0.62), (0.3, 0.24)),
    Stroke::Arrow(Accent, (0.5, 0.62), (0.5, 0.16)),
    Stroke::Arrow(Accent, (0.7, 0.62), (0.7, 0.24)),
];

/// Grains with water between them.
const VALUES: &[Stroke] = &[
    Stroke::Circle(Plain, (0.32, 0.36), 0.18),
    Stroke::Circle(Plain, (0.7, 0.36), 0.18),
    Stroke::Circle(Plain, (0.5, 0.7), 0.18),
    Stroke::Circle(Accent, (0.51, 0.48), 0.05),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_settling", "Settling Ground", ""),
    (
        "prompt_ana_case_settling",
        "Say how long it settles, then OK",
        "",
    ),
    (
        "map_ask_settling",
        "How far does wet ground settle, and how long does it take?",
        "",
    ),
    ("tb_ana_settling", "SETTLING GROUND", ""),
    ("ana_drained_faces", "Drained Faces", ""),
    ("ana_wet_ground", "Wet Ground", ""),
    (
        "err_ana_no_settling_case",
        "Add a Settling Ground study first",
        "",
    ),
    ("ana_missing_drained", "Drained Faces", ""),
    ("f_ana_settling_end", "Until", ""),
    ("f_ana_settling_steps", "Steps", ""),
    ("f_ana_wet_lets", "Water goes through at (mm/s)", ""),
    (
        "f_ana_wet_young",
        "Young's modulus of the ground (0: of the material)",
        "",
    ),
    ("f_ana_wet_poisson", "Poisson's ratio of the ground", ""),
    (
        "f_ana_wet_storage",
        "Water it takes up under pressure (1/MPa)",
        "",
    ),
    (
        "f_ana_wet_share",
        "Share of the pressure that carries (Biot)",
        "",
    ),
    ("ana_field_pore_pressure", "Pressure of the water", ""),
    ("f_ana_settling_table", "Over time", ""),
    ("ana_col_settled", "Largest way", ""),
    ("ana_col_water", "Pressure of the water", ""),
    ("f_ana_settling_chart", "Settling over time", ""),
    (
        "f_ana_settling_water_chart",
        "Pressure of the water over time",
        "",
    ),
    ("ana_axis_settling_time", "Time", ""),
    ("ana_axis_settled", "Largest way", ""),
    ("ana_axis_water", "Pressure of the water", ""),
    ("ana_settling_settled", "Settling at the end", ""),
    ("ana_settling_water", "Pressure of the water at the end", ""),
    (
        "ana_settling_stress",
        "Largest stress the ground carries",
        "",
    ),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/coupled/settling.rs",
    "crates/kangal-cmd-analysis/src/forms/coupled/settling.rs",
    "crates/kangal-analysis/src/coupled/settling.rs",
    "crates/kangal-coupled/src/settling.rs",
];
const ON_FACES: &str = "commands::analysis_supports::OnFaces (What::Load(Load::Form))";

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_settling",
        summary: en("Adds a case that follows wet ground as it settles under a load while the water leaves its pores."),
        when: en("For clay under foundations and fills: at first the water carries the load, then the ground does, and it settles over days to years. Also for other soft things full of liquid."),
        steps: &[
            en("Draw the ground as bodies, layer by layer, as wide and deep as it takes part."),
            en("Click Settling Ground, type how long, and click OK."),
            en("Click Wet Ground for each layer and type its values."),
            en("Click Drained Faces and pick the faces the water leaves through, usually the top."),
            en("Hold the foot and the sides, put the load on, and click Compute."),
        ],
        inputs: &[
            en("Until: counted from the moment the load is there."),
            en("Steps: they follow the course; the result says when the first one is too short for the elements."),
            en("Size of the elements: from the mesh of the study. They have straight edges; the ways inside them bend."),
        ],
        creates: en("Settling Ground.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("All other faces let no water through. Slide the sides along a Surface Slider when the load is wide, and take the block some times as wide as the load when it is not. The weight of the ground is not taken: it has settled under that before. The ground is elastic: what stays pressed together after unloading, creep and slips are not in it."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form); forms::coupled::settling -> kangal_analysis::coupled::compute_settling", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_drained_faces",
        summary: en("Says through which faces the water leaves."),
        when: en("In a Settling Ground study: the free surface, a layer of sand or a drain."),
        steps: &[
            en("Click the faces."),
            en("Click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: the pressure of the water is zero there from the first moment on."),
        ],
        creates: en("Drained Faces.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The time grows with the square of the way to the nearest drained face: half the way, a quarter of the time."),
        dev: dev(ON_FACES, FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_wet_ground",
        summary: en("Gives bodies the values of ground full of water."),
        when: en("In a Settling Ground study, for each layer."),
        steps: &[
            en("Click a face of each body of the layer."),
            en("Type the values and click OK."),
        ],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: one of each body with these values."),
            en("Water goes through at: the permeability by Darcy, for water. About 1e-6 mm/s for clay, 1e-3 for silt, above 0.1 for sand."),
            en("Young's modulus and Poisson's ratio of the ground without the water; 0 takes those of the material."),
            en("Water it takes up under pressure: by the squeeze of the water in the pores; for full pores the share of pores divided by 2200 MPa."),
            en("Share of the pressure that carries: 1 for soils, less for rock."),
        ],
        creates: en("Wet Ground.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The permeability of real ground is known to a factor of three at best, and so is the time. The way at the end does not depend on it."),
        dev: dev(ON_FACES, FILES, "Study::loads (Load::Form)"),
    },
];
