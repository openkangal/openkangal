// SPDX-License-Identifier: AGPL-3.0-or-later
//! Burst Speed study in the window: its command, words, help and icon.

use super::compute;
use crate::analysis::BURST;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &BURST,
    engine: Engine::Solutions(compute),
    entries: None,
    create: |_| study(&BURST),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_burst", CASE)],
};

/// A disc whose halves fly apart.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.42, 0.12),
            (0.2, 0.2),
            (0.06, 0.42),
            (0.08, 0.66),
            (0.24, 0.84),
            (0.42, 0.88),
            (0.36, 0.7),
            (0.44, 0.5),
            (0.36, 0.3),
            (0.42, 0.12),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.6, 0.12),
            (0.8, 0.2),
            (0.94, 0.42),
            (0.92, 0.66),
            (0.76, 0.84),
            (0.6, 0.88),
            (0.54, 0.7),
            (0.62, 0.5),
            (0.54, 0.3),
            (0.6, 0.12),
        ],
    ),
    Stroke::Arrow(Accent, (0.3, 0.5), (0.12, 0.5)),
    Stroke::Arrow(Accent, (0.7, 0.5), (0.88, 0.5)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_burst", "Burst Speed", ""),
    (
        "prompt_ana_case_burst",
        "Choose the static case in which it turns and the speed it has to stand, then OK",
        "",
    ),
    (
        "map_ask_burst",
        "How fast may a turning body run until it yields, and until it bursts?",
        "",
    ),
    ("ana_feed_spin", "Turning", ""),
    ("f_ana_feed_spin", "Case in which it turns", ""),
    (
        "ana_missing_spin",
        "a static case with a rotation as its load",
        "",
    ),
    ("ana_feed_stays", "What stays", ""),
    (
        "f_ana_feed_stays",
        "What stays at any speed (heat, press fit)",
        "",
    ),
    ("ana_feed_warmth", "Temperature of the strengths", ""),
    ("f_ana_feed_warmth", "Strengths at the temperatures of", ""),
    (
        "f_ana_burst_factor",
        "Part of the tensile strength the mean hoop stress may reach",
        "",
    ),
    (
        "f_ana_burst_over",
        "Speed it has to stand, % of its speed",
        "",
    ),
    (
        "f_ana_burst_carried",
        "Mass it carries that is not in the model",
        "",
    ),
    (
        "f_ana_burst_radius",
        "Distance of that mass from the axis",
        "",
    ),
    ("ana_burst_running", "Speed of the case", ""),
    ("ana_burst_speed", "Burst speed", ""),
    ("ana_burst_times", "Burst speed over its speed", ""),
    ("ana_yield_speed", "Speed at which it yields first", ""),
    ("ana_yield_times", "Yield speed over its speed", ""),
    ("ana_bore_speed", "Speed at which the bore yields", ""),
    ("ana_mean_hoop", "Mean hoop stress over the section", ""),
    ("ana_burst_section", "Section that goes all round", ""),
    ("ana_field_yield_speed", "Yield speed", ""),
    ("ana_field_yield_used", "Yield strength used", ""),
    ("f_ana_burst_bodies", "Bodies", ""),
    ("ana_col_burst_section", "Section all round", ""),
    ("ana_col_burst_hoop", "Mean hoop stress alone", ""),
    ("ana_col_burst_tensile", "Tensile strength", ""),
    ("ana_col_burst_alone", "Bursts alone at", ""),
    ("ana_col_burst_yields", "Yields from", ""),
    ("f_ana_burst_chart", "Stress over the speed", ""),
    ("ana_axis_burst_speed", "Speed", ""),
    ("ana_axis_burst_stress", "Stress", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/burst.rs",
    "crates/kangal-cmd-analysis/src/forms/burst/mod.rs",
    "crates/kangal-rotor/src/burst/mod.rs",
    "docs/design/burst.md",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_burst",
    summary: en("Adds a case that says at which speed a turning body yields and at which it bursts, and whether that is enough."),
    when: en("For anything that turns fast: a flywheel, a grinding disc, a pulley, a fan or a bladed wheel, after a static case with a rotation has been computed."),
    steps: &[
        en("Add a Rotation to a Static study and compute it."),
        en("Click Burst Speed, choose that case, type the speed it has to stand in percent of its speed, and click OK."),
        en("Click Compute and read the verdict in Results. The picture shows for each place the speed at which it yields."),
    ],
    inputs: &[
        en("Case in which it turns: one rotation, and nothing else that would not grow with the speed."),
        en("What stays at any speed: a case with the stresses of heat or of a press fit, on the same mesh."),
        en("Strengths at the temperatures of: a study of heat on the same mesh. Without one the temperature of the analysis counts. The tensile strength is taken where a body is hottest."),
        en("Part of the tensile strength: sound metal discs burst when their mean hoop stress was 0.76 to 1.0 of it (NACA TN 1667); 0.75 is on the safe side of all of them."),
        en("Speed it has to stand: 120 % is a rule for rotors in aircraft (14 CFR 33.27). Other machines have rules of their own."),
        en("Mass it carries: what is fixed to it and not drawn, such as inserted blades or balance weights."),
    ],
    creates: en("Burst Speed.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("Spokes, vanes and keyways pull at the ring but do not hold it: only the section that is there at every angle counts. A body can yield at its bore long before it bursts, which costs it its fit and balance. An estimate: a burst test behind a shield decides."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, BURST); forms::burst -> kangal_rotor::burst", FILES, "Analysis::studies (analysis::Study)"),
}];
