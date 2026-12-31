// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cavitation study in the window: its command, words, help and icon.

use super::CavityEngine;
use crate::analysis::CAVITATION;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &CAVITATION,
    engine: Engine::Own(&CavityEngine),
    entries: None,
    create: |_| study(&CAVITATION),
    loads: &[],
    group: "tb_ana_cavitation",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_cavitation", CASE)],
};

/// A passage with a narrow place and bubbles behind it.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.06, 0.2),
            (0.32, 0.2),
            (0.32, 0.38),
            (0.5, 0.38),
            (0.5, 0.2),
            (0.94, 0.2),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.06, 0.8),
            (0.32, 0.8),
            (0.32, 0.62),
            (0.5, 0.62),
            (0.5, 0.8),
            (0.94, 0.8),
        ],
    ),
    Stroke::Arrow(Accent, (0.08, 0.5), (0.44, 0.5)),
    Stroke::Circle(Accent, (0.6, 0.42), 0.05),
    Stroke::Circle(Accent, (0.7, 0.58), 0.07),
    Stroke::Circle(Accent, (0.82, 0.42), 0.04),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_cavitation", "Cavitation", ""),
    (
        "prompt_ana_case_cavitation",
        "Say which liquid it is and the pressure around, then OK",
        "",
    ),
    (
        "map_ask_cavitation",
        "Does the liquid boil in a narrow place, and how much does that hold the flow back?",
        "",
    ),
    ("tb_ana_cavitation", "CAVITATION", ""),
    ("f_ana_cavity_liquid", "Liquid", ""),
    ("f_ana_cavity_temperature", "Temperature of the water", ""),
    ("f_ana_cavity_boils", "Pressure of its vapour, absolute", ""),
    ("f_ana_cavity_vapour_density", "Density of the vapour", ""),
    (
        "f_ana_cavity_vapour_viscosity",
        "Viscosity of the vapour, mPa\u{b7}s",
        "",
    ),
    ("f_ana_cavity_around", "Pressure around, absolute", ""),
    (
        "f_ana_cavity_bore",
        "Bore of the narrowest place (0: not told)",
        "",
    ),
    (
        "f_ana_cavity_compared",
        "Compare with a flow without vapour",
        "",
    ),
    ("f_ana_cavity_turbulent", "Turbulent", ""),
    ("ana_cavity_told", "By the speed", ""),
    ("ana_cavity_never", "Never", ""),
    ("ana_cavity_always", "Always", ""),
    (
        "f_ana_cavity_bubbles",
        "Bubbles in a cubic metre, as a power of ten",
        "",
    ),
    (
        "f_ana_cavity_bubble_size",
        "Their size at rest, \u{b5}m",
        "",
    ),
    ("ana_vapour_share", "Vapour beside the wall, 0 to 1", ""),
    ("f_ana_cavity_ends", "What passes the openings", ""),
    ("ana_cavity_mass", "Mass flow, kg/s", ""),
    ("ana_cavity_less", "Held back by the vapour, %", ""),
    ("ana_cavity_vapour", "Vapour, mm\u{b3}", ""),
    ("ana_cavity_largest", "Largest share of vapour, %", ""),
    ("ana_cavity_discharge", "Discharge coefficient", ""),
    ("ana_cavity_kv", "Flow coefficient Kv, m\u{b3}/h", ""),
    ("ana_cavity_number", "Cavitation number", ""),
    ("ana_cavity_lowest", "Lowest pressure, absolute", ""),
    ("f_ana_cavity_mass_chart", "Mass flow over the time", ""),
    ("f_ana_cavity_vapour_chart", "Vapour over the time", ""),
    ("ana_axis_cavity_time", "Time since the start", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/cavitation.rs",
    "crates/kangal-cmd-analysis/src/forms/cavitation/mod.rs",
    "crates/kangal-analysis/src/flow/cavity.rs",
    "crates/kangal-flow/src/two/vapour/mod.rs",
    "docs/design/flow-two-fluids.md",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_cavitation",
    summary: en("Adds a case that computes a liquid through a passage and the vapour it turns into where its pressure falls below that of its vapour."),
    when: en("For orifices, valves, nozzles and throttles with a large drop of pressure: whether the liquid boils, where, and how much less passes for it."),
    steps: &[
        en("Click Cavitation, choose the liquid and its temperature, type the pressure around, and click OK."),
        en("Click Opening at both ends of the passage and type their pressures, or Inlet at one of them for a known flow. The pressures count over that around."),
        en("Click Compute. The flow is followed until it stands; Stop works at any time."),
        en("In Results look at the sentence on top, at Vapour beside the wall, and with a cut at the vapour and the speed inside."),
    ],
    inputs: &[
        en("Liquid: water at a temperature, whose vapour is known, or own values with the pressure of the vapour, absolute."),
        en("Pressure around, absolute: the openings count from it. In the open air 0.1013 MPa."),
        en("Bore of the narrowest place: gives the discharge coefficient, and says how large the eddies get. 0: that of the narrowest opening, which is too large for a small hole in a wide pipe."),
        en("Compare with a flow without vapour: computes twice, and tells how much the vapour holds back."),
        en("Turbulent: by the Reynolds number, or as you say."),
        en("Bubbles and their size at rest: those any liquid holds. The usual values are for ordinary water."),
        en("Cells: the narrowest place needs at least eight cells across."),
    ],
    creates: en("Cavitation.n with its loads, solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("One opening needs a pressure, as the vapour has to push something out. Liquid and vapour move as one; dissolved air, noise and wear are not computed. Eddies follow a plain rule, so trust the flow through the narrowest place more than the loss far behind it. A Static study can take what the walls bear as its load (Pressure and friction of)."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, CAVITATION); forms::cavitation -> kangal_analysis::flow::compute_cavity -> kangal_flow::two::solve_cavity", FILES, "Analysis::studies (analysis::Study)"),
}];
