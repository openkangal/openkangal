// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Flow and Structure study (docs/design/flow-structure.md).

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/flow_structure.rs",
    "crates/kangal-cmd-analysis/src/forms/flow_structure/mod.rs",
    "crates/kangal-analysis/src/flow_structure/mod.rs",
    "crates/kangal-flow/src/moving/mod.rs",
    "docs/design/flow-structure.md",
];

pub(super) const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_flow_structure",
    summary: en("Adds a case in which a flow bends the parts it passes and the bent parts change the flow, until both stand still."),
    when: en("For soft or thin parts in a flow: membranes, reeds, hoses, flaps, thin blades and walls of channels, where the shape under load changes what passes. When the part hardly bends, a flow case and a static case with its pressure cost far less."),
    steps: &[
        en("Put the parts into the analysis with their materials."),
        en("Click Flow and Structure, say whether the fluid is inside the parts or around them, choose the fluid, and click OK."),
        en("For a flow through parts add Inlet and Opening on their ends. Around parts the speed and its direction are enough."),
        en("Hold the parts with restraints as in a static case. Pressure, forces and weight can act too."),
        en("Click Compute."),
    ],
    inputs: &[
        en("The fluid is: inside the parts, which close it in but for the inlets and openings, or around them."),
        en("Fluid: water or air at 20 °C, or a density and a viscosity of your own."),
        en("Stream: its speed, where it flows, and the side on which the parts stand on a flat ground."),
        en("Swirls, cells, halved at walls, rounds at most: as in the flow cases. A wall should not be thinner than the cells, and a thin part needs several over what it bends by."),
        en("Rounds of flow and parts at most: 5 to 10 are usual; soft parts in water need more. Over time they hold for each step."),
        en("Follow it over time: the parts are let go in the steady flow past them and swing, come to rest or flutter. Type how long and in how many steps, 40 or more for a swing."),
        en("The mesh of the study is that of the parts."),
    ],
    creates: en("Flow and Structure.n with its restraints, loads, solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("Results compares loss, flow and forces with those past the stiff part, shows each round, and says when no state at rest was reached. Over time it charts the place that moves most, tells how often it swings and says when the swing grows. Pictures show displacement, stress, the pressure at the walls and the speed in the bent room. The parts are elastic and bend little: turns beyond about 9° and walls that are stretched taut are pointed out. The fluid is not pressed together and carries no heat. Around an opening the wall moves only along its plane."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, FLOW_STRUCTURE); forms::flow_structure -> kangal_analysis::flow_structure::{steady, over_time}", FILES, "Analysis::studies (analysis::Study)"),
}];
