// SPDX-License-Identifier: AGPL-3.0-or-later
//! Coated Channel in the window: its command, words, help and icon.

use super::CoatedEngine;
use crate::analysis::COATED;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &COATED,
    engine: Engine::Own(&CoatedEngine),
    entries: None,
    create: |_| study(&COATED),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_coated", CASE)],
};

/// A channel between two coated walls, gas that enters and gas that goes to the wall.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Accent,
        &[(0.06, 0.16), (0.94, 0.16), (0.94, 0.28), (0.06, 0.28)],
    ),
    Stroke::Closed(
        Accent,
        &[(0.06, 0.72), (0.94, 0.72), (0.94, 0.84), (0.06, 0.84)],
    ),
    Stroke::Arrow(Plain, (0.06, 0.5), (0.6, 0.5)),
    Stroke::Arrow(Plain, (0.62, 0.46), (0.78, 0.3)),
    Stroke::Arrow(Plain, (0.62, 0.54), (0.78, 0.7)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_coated", "Coated Channel", ""),
    (
        "prompt_ana_case_coated",
        "Give the channels, the gas and what the wall takes, then OK",
        "",
    ),
    (
        "map_ask_coated",
        "How much of a gas does a catalyst with coated channels take out?",
        "",
    ),
    ("f_ana_coat_across", "Channel across", ""),
    ("f_ana_coat_length", "Channel length", ""),
    ("f_ana_coat_channels", "Channels beside each other", ""),
    ("f_ana_coat_speed", "Mean speed in them", ""),
    ("f_ana_coat_temperature", "Temperature", ""),
    ("f_ana_coat_pressure", "Pressure, absolute", ""),
    ("f_ana_coat_gas", "Gas that reacts, thin in air", ""),
    ("f_ana_coat_reacts", "What the wall takes", ""),
    ("ana_coat_by_speed", "By a speed at the wall", ""),
    ("ana_coat_by_sticking", "A part of all that hits it", ""),
    ("f_ana_coat_wall", "Speed at the wall", ""),
    ("f_ana_coat_known_at", "Known at", ""),
    ("f_ana_coat_barrier", "Barrier, kJ/mol", ""),
    ("f_ana_coat_coat", "Thick, porous coat", ""),
    ("f_ana_coat_inside", "Gas spreads in it, mm\u{b2}/s", ""),
    ("f_ana_coat_sticks", "Part that stays, 0 to 1", ""),
    ("ana_coat_taken", "Gas taken, %", ""),
    ("ana_coat_by_hand", "The same by hand, %", ""),
    ("ana_coat_most", "Taken if the coat were perfect, %", ""),
    (
        "ana_coat_in_gas",
        "Held back in the gas, not the wall, %",
        "",
    ),
    ("ana_coat_works", "Part of the coat at work, %", ""),
    ("ana_coat_wall", "Speed at the wall, as it counts", ""),
    ("ana_coat_nine_tenths", "Way until 90 % are taken", ""),
    ("ana_coat_flow", "Gas through all channels, m\u{b3}/s", ""),
    ("ana_axis_coat_way", "Way", ""),
    ("ana_axis_coat_left", "Left, %", ""),
    ("ana_axis_coat_warmth", "Temperature", ""),
    ("ana_coat_chart_along", "What is left along the channel", ""),
    ("ana_coat_chart_warmth", "Taken over the temperature", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/coated.rs",
    "crates/kangal-cmd-analysis/src/forms/coated/mod.rs",
    "crates/kangal-burn/src/coated.rs",
    "docs/design/coated-channels.md",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_coated",
    summary: en("Adds a study of round channels whose coated wall takes a gas out of the air that runs through: how much is taken, and whether the coat or the stream holds it back."),
    when: en("To size a catalyst: how many channels, how narrow and how long. It needs no mesh and takes no time."),
    steps: &[
        en("Click Coated Channel and type bore, length and number of the channels and the speed in them."),
        en("Choose the gas and type what the wall takes: a speed measured for your coat, or the part of all that hits it that stays."),
        en("Click OK, then Compute, and look at the gas taken and the curves in Results."),
    ],
    inputs: &[
        en("Speed at the wall: the amount taken on a square metre in a second over the concentration at the wall. It belongs to one coat; there is no usual number."),
        en("Known at and barrier: carry the speed to other temperatures. With a barrier Results has a curve over the temperature, for the same mass of gas."),
        en("Thick, porous coat: the speed is then that of all the coat at once, and the gas has to spread into it. Only a part of a thick one works."),
        en("Mean speed: at the temperature given. The stream must not swirl; a study with a Reynolds number above 2100 is refused."),
    ],
    creates: en("Coated Channel.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The same by hand uses one number for the film of gas at the wall. Near the inlet it says too little is taken. Not computed: walls whose places fill up, several gases that react with each other, the warmth of the reaction, and coated walls in a flow study."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, COATED); forms::coated -> kangal_burn::coated", FILES, "Analysis::studies (analysis::Study)"),
}];
