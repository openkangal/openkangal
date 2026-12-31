// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow Noise study in the window: its command, words, icon and help.

use super::FlowNoiseEngine;
use crate::analysis::FLOW_NOISE;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &FLOW_NOISE,
    engine: Engine::Own(&FlowNoiseEngine),
    create: |_| study(&FLOW_NOISE),
    loads: &[],
    entries: None,
    group: "tb_ana_sound",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_flow_noise", CASE)],
};

/// A nozzle, its jet, and waves from it.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.7), (0.3, 0.7), (0.42, 0.6)]),
    Stroke::Line(Plain, &[(0.08, 0.3), (0.3, 0.3), (0.42, 0.4)]),
    Stroke::Arrow(Plain, (0.14, 0.5), (0.6, 0.5)),
    Stroke::Line(Accent, &[(0.62, 0.68), (0.68, 0.76), (0.77, 0.79)]),
    Stroke::Line(Accent, &[(0.62, 0.32), (0.68, 0.24), (0.77, 0.21)]),
    Stroke::Line(Accent, &[(0.52, 0.76), (0.62, 0.88), (0.77, 0.92)]),
    Stroke::Line(Accent, &[(0.52, 0.24), (0.62, 0.12), (0.77, 0.08)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_flow_noise", "Flow Noise", ""),
    (
        "prompt_ana_case_flow_noise",
        "Choose what makes the noise and give its flow, then OK",
        "",
    ),
    (
        "map_ask_flow_noise",
        "How loud is a fan, a jet or a pipe with flow?",
        "",
    ),
    ("f_ana_flow_source", "The noise comes from", ""),
    ("ana_flow_fan", "a fan", ""),
    ("ana_flow_jet", "a free jet of air", ""),
    ("ana_flow_pipe", "a straight pipe or duct with air", ""),
    ("f_ana_flow_fan_kind", "Kind of fan", ""),
    ("ana_fan_backward", "drum, blades leaning back", ""),
    ("ana_fan_forward", "drum, blades leaning forward", ""),
    ("ana_fan_radial", "wheel of straight blades", ""),
    (
        "ana_fan_vane_axial",
        "axial, in a pipe with guide vanes",
        "",
    ),
    ("ana_fan_tube_axial", "axial, in a pipe", ""),
    ("ana_fan_propeller", "propeller, in a wall or the open", ""),
    ("f_ana_flow_flow", "Flow, m\u{b3}/s", ""),
    ("f_ana_flow_rise", "Whole pressure it adds", ""),
    ("f_ana_flow_fan_diameter", "Diameter over the blades", ""),
    ("f_ana_flow_hub", "Hub over that diameter", ""),
    ("f_ana_flow_blades", "Blades", ""),
    ("f_ana_flow_speed", "Speed", ""),
    ("f_ana_flow_efficiency", "Efficiency, % of its best", ""),
    ("f_ana_flow_both_ends", "Inlet and outlet together", ""),
    ("f_ana_flow_jet_diameter", "Diameter of the nozzle", ""),
    ("f_ana_flow_jet_velocity", "Velocity of the jet", ""),
    ("f_ana_flow_jet_temperature", "Temperature of the jet", ""),
    ("f_ana_noise_section", "Section of the pipe", ""),
    ("f_ana_flow_pipe_velocity", "Velocity in the pipe", ""),
    ("f_ana_flow_distance", "Heard from a distance of", ""),
    ("f_ana_flow_floor", "It stands on a hard floor", ""),
    ("f_ana_flow_bands", "In bands an octave wide", ""),
    ("f_ana_flow_tones", "Single tones", ""),
    ("f_ana_flow_chart", "Level over the frequency", ""),
    ("ana_col_as_heard", "As heard, dB(A)", ""),
    ("ana_flow_power_level", "Sound power level", ""),
    (
        "ana_flow_power_level_a",
        "Sound power level as heard, dB(A)",
        "",
    ),
    ("ana_flow_level", "Level there", ""),
    ("ana_flow_level_a", "Level there as heard, dB(A)", ""),
    ("ana_flow_uncertainty", "Can be off by", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/sound/flow_noise.rs",
    "crates/kangal-cmd-analysis/src/forms/sound/flowing/mod.rs",
    "crates/kangal-sound/src/flowing/mod.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_flow_noise",
    summary: en("Adds a case that estimates how loud a fan, a free jet of air or a straight pipe with flow is, from published rules."),
    when: en("Early in a design, to see whether noise will matter and how much a slower or larger fan, nozzle or pipe brings."),
    steps: &[
        en("Click Flow Noise and choose what makes the noise."),
        en("Give its flow and size, and from how far it is heard, then click OK."),
        en("Click Compute, then Results: the levels in bands, the tones and how far the estimate can be off."),
    ],
    inputs: &[
        en("Fan: its kind, flow, the pressure it adds, diameter, blades and speed. Efficiency, % of its best: 100 when it runs where it was made for; away from that point fans are louder. Inlet and outlet together, or one of them alone."),
        en("Jet: diameter of the nozzle, velocity up to that of sound, temperature. The air around has 20 \u{b0}C."),
        en("Pipe: section and mean velocity. Its level is that inside the pipe."),
        en("Distance, and whether it stands on a hard floor, which sends all the sound to one side."),
    ],
    creates: en("Flow Noise.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("No flow is computed and the shape of the part does not count: these are rules of thumb. Compare designs with them rather than trust a single level. A Judged Sound study makes the noise audible."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, FLOW_NOISE); forms::sound::flowing -> kangal_sound::flowing::{Fan, Jet, Pipe}", FILES, "Analysis::studies (analysis::Study)"),
}];
