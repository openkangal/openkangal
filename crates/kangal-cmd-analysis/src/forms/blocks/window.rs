// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks over Time in the window: its commands, words, help and icons.

use super::BlocksEngine;
use crate::analysis::BLOCKS;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Group, Place, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

pub(in crate::forms) static WINDOW: Window = Window {
    form: &BLOCKS,
    engine: Engine::Own(&BlocksEngine),
    entries: None,
    create: |_| study(&BLOCKS),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_blocks", CASE), (DRAW, DRAWN), (LEAVE, LEFT)],
};

/// The session runs them: they change what is shown (`diagram.rs`).
const DRAW: &str = "ana_draw_blocks";
const LEAVE: &str = "ana_leave_blocks";
const GROUP: &str = "tb_ana_blocks";

/// Behind the groups of the loads.
const ORDER: u32 = 58;

pub(in crate::forms) fn register(r: &mut Registrar, tab: &'static str) {
    r.group(Group {
        name: GROUP,
        place: Place::Ribbon(ANA, tab),
        order: ORDER,
        large: &[DRAW, LEAVE],
        small: &[],
    });
    for (n, id) in (1u32..).zip([DRAW, LEAVE]) {
        r.command(Cmd::new(id).on(ANA));
        r.item(GROUP, 10 * n, id);
    }
}

/// Two blocks and the wire that goes round.
const CASE: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.08, 0.24), (0.4, 0.24), (0.4, 0.5), (0.08, 0.5)]),
    Stroke::Closed(Plain, &[(0.6, 0.24), (0.92, 0.24), (0.92, 0.5), (0.6, 0.5)]),
    Stroke::Arrow(Accent, (0.4, 0.37), (0.6, 0.37)),
    Stroke::Line(Accent, &[(0.76, 0.5), (0.76, 0.78), (0.24, 0.78)]),
    Stroke::Arrow(Accent, (0.24, 0.78), (0.24, 0.52)),
];

const DRAWN: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.08, 0.2), (0.46, 0.2), (0.46, 0.5), (0.08, 0.5)]),
    Stroke::Line(Accent, &[(0.46, 0.35), (0.7, 0.35)]),
    Stroke::Line(Plain, &[(0.88, 0.42), (0.52, 0.86)]),
    Stroke::Line(Plain, &[(0.96, 0.5), (0.6, 0.94)]),
    Stroke::Line(Plain, &[(0.88, 0.42), (0.96, 0.5)]),
];

const LEFT: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.08, 0.24), (0.5, 0.24), (0.5, 0.76), (0.08, 0.76)],
    ),
    Stroke::Arrow(Accent, (0.36, 0.5), (0.94, 0.5)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_blocks", "Blocks over Time", ""),
    (
        "prompt_ana_case_blocks",
        "Say how long it runs, then OK and draw its blocks",
        "",
    ),
    (
        "map_ask_blocks",
        "How do a controller, machines and heat behave together over time?",
        "",
    ),
    (GROUP, "Blocks", ""),
    (DRAW, "Draw Blocks", ""),
    (LEAVE, "Leave Blocks", ""),
    ("blocks_title", "Blocks: {}", ""),
    (
        "blocks_start",
        "Double-click to add a block. Wires may go round. Put a Look At block where you want to see a value, then Compute.",
        "",
    ),
    ("blocks_close_tip", "Back to the study", ""),
    ("f_ana_blk_time", "Duration", ""),
    ("f_ana_blk_accuracy", "Steps in time", ""),
    ("ana_blk_usual", "Usual", ""),
    ("ana_blk_quick", "Quick", ""),
    ("ana_blk_fine", "Fine", ""),
    ("f_ana_blk_longest", "Longest step (0: as it needs)", ""),
    ("ana_blk_last", "Last value", ""),
    ("ana_blk_largest", "Largest value", ""),
    ("ana_blk_smallest", "Smallest value", ""),
    ("ana_blk_gain_margin", "Gain margin, times", ""),
    ("ana_blk_phase_margin", "Phase margin, degrees", ""),
    ("ana_blk_events", "Events", ""),
    ("ana_blk_ended", "Ended at", ""),
    ("ana_blk_table_lines", "What was looked at", ""),
    ("ana_blk_table_margins", "Margins of the loops", ""),
    ("ana_blk_col_name", "Name", ""),
    ("ana_blk_col_mean", "Mean over time", ""),
    ("ana_blk_col_time", "Time", ""),
    ("ana_blk_col_block", "Block", ""),
    ("ana_blk_col_what", "What happened", ""),
    ("ana_blk_col_gain_at", "at rad/s", ""),
    ("ana_blk_col_phase_at", "at rad/s", ""),
    ("ana_blk_chart_course", "What was looked at over time", ""),
    ("ana_blk_axis_value", "Value", ""),
    ("ana_blk_chart_gain", "Gain of the loops", ""),
    ("ana_blk_chart_phase", "Phase of the loops", ""),
    ("ana_blk_table_found", "Systems found from their signals", ""),
    ("ana_blk_col_number", "Number", ""),
    (
        "ana_blk_chart_found",
        "The found systems on their input alone",
        "",
    ),
    ("ana_blk_axis_turns", "rad/s", ""),
    ("ana_blk_axis_gain", "Gain", ""),
    ("ana_blk_axis_phase", "Phase, degrees", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/blocks.rs",
    "crates/kangal-cmd-analysis/src/forms/blocks/mod.rs",
    "crates/kangal-core/src/diagram.rs",
    "crates/kangal-blocks/src/lib.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_blocks",
        summary: en("Adds a study that is drawn as blocks and wires and runs over time: signals, controllers, masses, springs, clutches, motors and heat stores."),
        when: en("For a controller with the machine it controls, a drive with clutch and stops, a heated part with its thermostat: whatever switches, sticks or goes round in a loop."),
        steps: &[
            en("Click Blocks over Time, type how long it runs, then OK."),
            en("Click Draw Blocks, add the blocks and wire them."),
            en("Put a Look At block where you want to see a value, and a Loop Cut into a loop whose gain and phase you want."),
            en("Click Compute and read the curves, the events and the margins in Results."),
        ],
        inputs: &[
            en("Duration: from 0 s on."),
            en("Steps in time: usual keeps the error of a step below a millionth of the value; take fine for what swings long without losing much."),
            en("Longest step: only when something short could be passed over; 0 leaves it to the program."),
        ],
        creates: en("Blocks over Time.n with its drawing and solution; one undo step."),
        shortcuts: NONE,
        tips: en("Everything is in SI units, temperatures in \u{b0}C. The numbers of the results, for sensors and goals, are those of the first Look At block. The shape of the document does not count."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, BLOCKS); forms::blocks -> kangal_blocks::look", FILES, "Study::diagram (kangal_artisan::GraphDoc)"),
    },
    ToolHelp {
        id: DRAW,
        summary: en("Brings the drawing of the current Blocks over Time study into the canvas."),
        when: en("To draw a block diagram or to change one."),
        steps: &[
            en("Choose the study in the tree and click Draw Blocks."),
            en("Double-click the canvas and type the name of a block to add it. Select it to change its numbers and its name."),
            en("Drag from an output on the right of a block to an input on the left of another one."),
        ],
        inputs: &[
            en("Wires between numbers go one way; an input takes one."),
            en("Wires between shafts, rods and places with a temperature hold for both sides: what is joined moves as one, and any number of them may meet."),
        ],
        creates: en("Each change of the drawing is one undo step."),
        shortcuts: NONE,
        tips: en("A block with one shaft has it on both sides, so that it can be wired from either. A block Equations takes a model written as text; a Twin corrects such a model by measured courses; Found System finds a linear system between two signals. What Equations refuses (functions, stream joints, whole libraries) can still come in: a free compiler of the language outside of this program turns the model into an exchange file, and that is a Packed Model. Clutches and hard stops need an inertia, a mass or a frame at each of their shafts. A Packed Model runs only from the command line, for a file you allowed there by its hash."),
        dev: dev("Session::draw_blocks, Session::diagram_edit; palette: kangal_blocks::palette", FILES, "Sources::drawing, Study::diagram"),
    },
    ToolHelp {
        id: LEAVE,
        summary: en("Closes the drawing and shows the study again."),
        when: en("When the blocks are drawn."),
        steps: &[en("Click Leave Blocks, or Close over the canvas.")],
        inputs: &[],
        creates: en("Nothing; the drawing is kept with the study."),
        shortcuts: NONE,
        tips: en("Compute works while the drawing is open too."),
        dev: dev("Session::leave_blocks", FILES, "Sources::drawing"),
    },
];
