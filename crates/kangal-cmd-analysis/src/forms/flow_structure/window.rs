// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow and Structure study in the window: its command, words and icon.

use super::help::HELP;
use super::FlowStructureEngine;
use crate::analysis::FLOW_STRUCTURE;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &FLOW_STRUCTURE,
    engine: Engine::Mesh(&FlowStructureEngine),
    entries: None,
    create: |_| study(&FLOW_STRUCTURE),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_flow_structure", CASE)],
};

/// A leaf bent by a stream.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.1, 0.9), (0.9, 0.9)]),
    Stroke::Line(
        Plain,
        &[(0.42, 0.9), (0.44, 0.66), (0.52, 0.42), (0.66, 0.22)],
    ),
    Stroke::Arrow(Accent, (0.08, 0.3), (0.38, 0.3)),
    Stroke::Arrow(Accent, (0.08, 0.52), (0.32, 0.52)),
    Stroke::Arrow(Accent, (0.62, 0.12), (0.92, 0.12)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_flow_structure", "Flow and Structure", ""),
    (
        "prompt_ana_case_flow_structure",
        "Say where the fluid is and choose it, then OK; the parts must be held",
        "",
    ),
    (
        "map_ask_flow_structure",
        "How far does a flow bend a part, and what does the bent part do to the flow?",
        "",
    ),
    ("f_ana_fsi_place", "The fluid is", ""),
    ("ana_fsi_through", "Inside the parts", ""),
    ("ana_fsi_around", "Around the parts", ""),
    ("f_ana_fsi_speed", "Speed of the stream", ""),
    ("f_ana_fsi_toward", "It flows", ""),
    ("f_ana_fsi_ground", "The parts stand on a ground", ""),
    ("ana_fsi_no_ground", "None", ""),
    ("f_ana_fsi_swirls", "Turbulence", ""),
    (
        "f_ana_fsi_rounds",
        "Rounds of flow and parts at most, over time in each step",
        "",
    ),
    ("f_ana_fsi_against", "Against the stiff part", ""),
    ("ana_col_fsi_stiff", "Stiff", ""),
    ("ana_col_fsi_bent", "Bent", ""),
    ("ana_col_fsi_change", "Change", ""),
    ("f_ana_fsi_settling", "How flow and part agreed", ""),
    ("ana_col_fsi_round", "Round", ""),
    ("ana_col_fsi_displacement", "Largest displacement", ""),
    ("ana_col_fsi_left", "Not agreed yet", ""),
    ("ana_col_fsi_force", "Force of the flow", ""),
    (
        "ana_fsi_one_way",
        "Displacement by the flow past the stiff part",
        "",
    ),
    ("ana_fsi_loss", "Loss of total pressure", ""),
    ("ana_fsi_loss_stiff", "Loss past the stiff part", ""),
    ("ana_fsi_flow", "Flow, l/min", ""),
    ("ana_fsi_flow_stiff", "Flow past the stiff part, l/min", ""),
    ("ana_fsi_force", "Force of the flow", ""),
    ("ana_fsi_force_stiff", "Force on the stiff part", ""),
    ("ana_fsi_left", "Not reached", ""),
    ("ana_fsi_beats", "It swings", ""),
    ("ana_fsi_mean", "Mean displacement there", ""),
    ("ana_fsi_half", "Swing to each side", ""),
    ("f_ana_fsi_time", "Follow it for", ""),
    ("f_ana_fsi_moments", "Moments", ""),
    ("ana_axis_fsi_time", "Time", ""),
    ("f_ana_fsi_forces", "Force of the flow over time", ""),
    ("f_ana_fsi_losses", "Loss over time", ""),
    ("f_ana_fsi_course", "The place that moves most", ""),
    ("ana_col_fsi_place", "Displacement there", ""),
];
