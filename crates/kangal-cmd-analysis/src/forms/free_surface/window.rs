// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free Surface study in the window: its commands, words, help and icons.

use super::FreeEngine;
use crate::analysis::{Filled, StudyKind, FREE_SURFACE};
use crate::command::Command;
use crate::commands::analysis_studies::StudySetup;
use crate::engines::Engine;
use crate::forms::{load, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &FREE_SURFACE,
    engine: Engine::Own(&FreeEngine),
    entries: None,
    create: |_| giving_way(),
    loads: &[
        |_| load(FREE_SURFACE.loads[0]),
        |_| load(FREE_SURFACE.loads[1]),
        |_| load(FREE_SURFACE.loads[2]),
        |_| load(FREE_SURFACE.loads[3]),
    ],
    group: "tb_ana_free_surface",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_free_surface", CASE),
        ("ana_free_inlet", INLET),
        ("ana_free_opening", OPENING),
        ("ana_liquid_body", BODY),
        ("ana_free_level", LEVEL),
    ],
};

/// In a new study gas that is shut in presses back; one of an older file keeps what it had.
fn giving_way() -> Box<dyn Command> {
    let usual = Filled::usual(&FREE_SURFACE);
    let own = usual.with("shut", 1.0).unwrap_or(usual);
    Box::new(StudySetup::new(StudyKind::Form(own)))
}

/// Water that goes on beyond an open side, with a wave.
const LEVEL: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.5, 0.12), (0.5, 0.36)]),
    Stroke::Line(Plain, &[(0.06, 0.88), (0.94, 0.88)]),
    Stroke::Line(
        Accent,
        &[
            (0.06, 0.5),
            (0.2, 0.42),
            (0.36, 0.5),
            (0.5, 0.56),
            (0.66, 0.5),
            (0.8, 0.44),
            (0.94, 0.5),
        ],
    ),
    Stroke::Arrow(Accent, (0.2, 0.72), (0.76, 0.72)),
];

/// A closed tank with a wave between two fluids.
const CASE: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.1, 0.14), (0.9, 0.14), (0.9, 0.88), (0.1, 0.88)]),
    Stroke::Line(
        Accent,
        &[
            (0.1, 0.42),
            (0.26, 0.38),
            (0.42, 0.44),
            (0.58, 0.54),
            (0.74, 0.58),
            (0.9, 0.54),
        ],
    ),
    Stroke::Line(Accent, &[(0.24, 0.7), (0.5, 0.7)]),
    Stroke::Line(Accent, &[(0.56, 0.78), (0.76, 0.78)]),
];

/// A pipe that runs into a tank.
const INLET: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.36, 0.3), (0.36, 0.9), (0.9, 0.9), (0.9, 0.3)]),
    Stroke::Arrow(Accent, (0.06, 0.44), (0.62, 0.44)),
    Stroke::Line(Accent, &[(0.36, 0.7), (0.9, 0.7)]),
];

/// A vessel whose mouth is open.
const OPENING: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.3, 0.2),
            (0.3, 0.4),
            (0.12, 0.5),
            (0.12, 0.9),
            (0.88, 0.9),
            (0.88, 0.5),
            (0.7, 0.4),
            (0.7, 0.2),
        ],
    ),
    Stroke::Arrow(Accent, (0.5, 0.5), (0.5, 0.08)),
    Stroke::Line(Accent, &[(0.12, 0.7), (0.88, 0.7)]),
];

/// A block of liquid in the corner of a tank.
const BODY: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.1, 0.16), (0.1, 0.9), (0.9, 0.9), (0.9, 0.16)]),
    Stroke::Closed(Accent, &[(0.1, 0.3), (0.42, 0.3), (0.42, 0.9), (0.1, 0.9)]),
    Stroke::Line(Accent, &[(0.18, 0.5), (0.34, 0.5)]),
    Stroke::Line(Accent, &[(0.18, 0.68), (0.34, 0.68)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_free_surface", "Free Surface", ""),
    (
        "prompt_ana_case_free_surface",
        "Describe the liquid, how high it stands and how the tank moves, then OK",
        "",
    ),
    (
        "map_ask_free_surface",
        "How does the liquid in a tank slosh, fill or run out, and what do the walls bear?",
        "",
    ),
    ("tb_ana_free_surface", "FREE SURFACE", ""),
    ("ana_free_inlet", "Liquid Inlet", ""),
    ("ana_free_opening", "Open Mouth", ""),
    ("ana_liquid_body", "Liquid Body", ""),
    ("err_ana_no_free_case", "Add a Free Surface study first", ""),
    ("f_ana_free_volume", "Flow, l/min (below 0: drawn out)", ""),
    ("f_ana_free_pressure", "Pressure over that around", ""),
    ("f_ana_free_gas_density", "Density of the gas above it", ""),
    (
        "f_ana_free_gas_viscosity",
        "Viscosity of the gas, mPa\u{b7}s (air: 0.018)",
        "",
    ),
    (
        "f_ana_free_filled",
        "Filled at the start, % of the height",
        "",
    ),
    ("f_ana_free_is_room", "The body is the room itself", ""),
    ("f_ana_free_moves", "The tank", ""),
    ("ana_free_stands", "Stands still", ""),
    ("ana_free_shaken", "Is shaken to and fro", ""),
    ("ana_free_pushed", "Is sped up or braked", ""),
    ("f_ana_free_push", "Sped up by, m/s\u{b2}", ""),
    ("f_ana_free_lasts", "For so long", ""),
    ("f_ana_free_tension", "With surface tension", ""),
    (
        "f_ana_free_strength",
        "Surface tension, mN/m (water: 72.8)",
        "",
    ),
    (
        "f_ana_free_angle",
        "Angle at the wall, through the liquid",
        "",
    ),
    ("ana_free_level", "Water Level", ""),
    (
        "f_ana_free_level",
        "Level over the lowest place of the room",
        "",
    ),
    ("f_ana_free_swallows", "Swallows the waves that go out", ""),
    ("f_ana_free_waves", "Waves come in", ""),
    ("f_ana_free_wave_height", "From the level to a crest", ""),
    ("f_ana_free_wave_period", "One wave takes", ""),
    ("f_ana_free_shut", "Gas that is shut in", ""),
    ("ana_free_shut_keeps", "Keeps its volume", ""),
    ("ana_free_shut_quick", "Presses back, quickly", ""),
    ("ana_free_shut_slow", "Presses back, slowly", ""),
    ("f_ana_free_around", "Pressure around, absolute", ""),
    ("ana_free_pocket", "Highest pressure of shut in gas", ""),
    ("f_ana_free_pocket_chart", "Pressure of shut in gas", ""),
    ("ana_axis_free_pocket", "Pressure over that around", ""),
    ("ana_surface_speed", "Speed of the surface", ""),
    ("ana_free_hardest", "Highest pressure on the walls", ""),
    (
        "ana_free_filled_end",
        "Filled at the end, % of the room",
        "",
    ),
    ("ana_free_sways", "The liquid sways at", ""),
    (
        "ana_free_lost",
        "Liquid gone astray, parts in a million",
        "",
    ),
    ("ana_axis_free_height", "Highest place of the surface", ""),
    (
        "f_ana_free_middle_chart",
        "Where the middle of the liquid is",
        "",
    ),
    ("ana_axis_free_middle", "Middle of the liquid", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/free_surface.rs",
    "crates/kangal-cmd-analysis/src/forms/free_surface/mod.rs",
    "crates/kangal-analysis/src/flow/free.rs",
    "crates/kangal-flow/src/two/mod.rs",
    "docs/design/flow-two-fluids.md",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_free_surface",
        summary: en("Adds a case that follows a liquid and the gas above it in the hollow of the parts: how it sloshes, falls, fills a vessel or runs out of it."),
        when: en("For a tank that is shaken, sped up or braked, a dam that breaks, a vessel that is filled or emptied through its openings: the level, the pressure and the force on the walls over the time. Where walls move against each other, such as a gear in its oil, take a Splashing study."),
        steps: &[
            en("Click Free Surface, type the density and viscosity of the liquid, how high it stands, how the tank moves and how long it is followed, and click OK."),
            en("Click Open Mouth for every opening to the air and Liquid Inlet where liquid is let in or drawn out. A tank that is closed all around needs neither."),
            en("Click Liquid Body for a body that stands where liquid is at the start, such as the column of a dam."),
            en("Click Compute. Its list says about how many cells and steps there will be, how much memory it needs and how long it takes. Stop works at any time."),
            en("In Results play the pictures. Speed of the surface shows the surface itself; pressure shows the walls; with a cut the liquid and the speed inside are seen."),
        ],
        inputs: &[
            en("Filled at the start: the lowest part of the room, in percent of its height, level against the weight. 0 when only Liquid Bodies or inlets bring liquid."),
            en("The body is the room itself: for a body drawn as the inside of the tank."),
            en("The tank: it stands still, is shaken to and fro along an axis by a way to each side, or is sped up for a time. The flow is told as seen from the tank."),
            en("It sticks to the walls: usual. Without it the liquid slides along them."),
            en("Gas that is shut in: where no way through gas leads to an opening, it presses back by its volume. Quickly is for hits and waves, when it has no time to give its heat away; slowly for a vessel that is filled in minutes. Keeps its volume leaves this out: the hit on it is then too hard and the level too low."),
            en("Surface tension and the angle at the wall: for drops, films and vessels of some millimetres. They make the steps short."),
            en("Cells: the usual ones are a 24th of the shortest side of the parts. A layer or a jet needs at least four cells across; half the size takes about sixteen times as long."),
            en("Halved at walls: smaller cells beside the walls make every step shorter. 0 is usual."),
        ],
        creates: en("Free Surface.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("It needs no mesh and no material; the parts are rigid walls. Weight acts along -Z unless the case has an Acceleration. The liquid is not pressed together, and bubbles smaller than a cell have no pressure of their own. Eddies smaller than a cell are left out. A Static study can take what the walls bear at the hardest moment as its load (Pressure and friction of)."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, FREE_SURFACE); forms::free_surface -> kangal_analysis::flow::compute_free -> kangal_flow::two::solve_two", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_free_inlet",
        summary: en("Lets liquid into the room of a Free Surface study, or draws out what is there."),
        when: en("To fill a tank through a pipe, or to empty it with a pump."),
        steps: &[en("Click Liquid Inlet, pick the flat face the pipe ends in or the wall of the pipe, type the flow, and click OK.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: a flat face stands for all its holes, the wall of a passage for its one end. Of a body that is the room itself, the flat face itself."),
            en("Flow: litres a minute through all its faces together. Below 0 it is drawn out, whether liquid or gas is there."),
            en("Begins at, Ends at (0: never)."),
        ],
        creates: en("Liquid Inlet.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("What comes in has to push something out: the room needs an Open Mouth too."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); kangal_analysis::flow::FreeDoes::Enters", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_free_opening",
        summary: en("Opens the room of a Free Surface study to still gas of a known pressure."),
        when: en("For the open top of a tank, a vent, or a drain that runs into the air."),
        steps: &[en("Click Open Mouth, pick the flat rim around the opening, and click OK.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: a flat face stands for all its holes, the wall of a passage for its one end. The rim of an open tank is such a face."),
            en("Pressure over that around: 0 for the open air."),
        ],
        creates: en("Open Mouth.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Liquid that leaves is gone; what comes back in is gas. Several mouths of one pressure stand in the same air."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); kangal_analysis::flow::FreeDoes::Open", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_free_level",
        summary: en("Lets the liquid of a Free Surface study go on beyond an open side, up to a level, with waves that come in or go out."),
        when: en("For a channel, a weir, a harbour or a ship in a piece of open water: the room is only a part of the whole."),
        steps: &[en("Click Water Level, pick the rim or the face the water goes on behind, type the level, and click OK. Once for each side.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: as for an Open Mouth. The side should reach from the bottom to above the highest wave."),
            en("Level: from the lowest place of the room, against the weight."),
            en("Swallows the waves that go out: a wave from inside runs on as if there were more water. It is exact for waves much longer than the water is deep; of shorter ones a tenth or so comes back. Without it the level is held, and waves are thrown back. A steady stream through such a side lifts or lowers its level by speed times the root of depth over weight."),
            en("Waves come in: half of their height, and the time from crest to crest. They grow over the first one."),
        ],
        creates: en("Water Level.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("A wave needs about twenty cells along its length and three over its height, or it dies in the cells. Look at the mass inside over the time: a room that fills up has a level at one side that does not fit the other."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); kangal_analysis::flow::FreeDoes::Level", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_liquid_body",
        summary: en("Makes bodies the liquid a Free Surface study begins with: they are no walls."),
        when: en("For a column that collapses, a drop that falls, or liquid that stands in one of two chambers."),
        steps: &[en("Draw a body where the liquid stands, click Liquid Body, pick any face of it, and click OK. Set Filled at the start of the study to 0 when there is no other liquid.")],
        inputs: &[
            en("Case: which case it goes into; asked for only when there are several."),
            en("Faces: any face of each body."),
        ],
        creates: en("Liquid Body.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("It is let go at the start, at rest. What of it lies in a wall counts for nothing."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); kangal_flow::two::Filled::Inside", FILES, "Study::loads (Load::Form)"),
    },
];
