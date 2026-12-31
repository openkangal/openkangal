// SPDX-License-Identifier: AGPL-3.0-or-later
//! The help of Battery Pack, Battery Cells and Battery Safety.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

pub(super) const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/battery/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/battery/mod.rs",
    "crates/kangal-battery/src/lib.rs",
];

pub(super) const PACK: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_battery_pack",
        summary: en("Adds a study of a battery made of the drawn cells: its voltage and charge under a load, how the cells share the current, and how warm each gets."),
        when: en("For the battery of a drone, a tool or a car: does it last for the flight or the drive, which cell gets too warm, and how much cooling is enough?"),
        steps: &[
            en("Draw the cells as bodies of an assembly or a part. The standard parts have round battery cells."),
            en("Click Battery Pack, say how many cells stand beside each other, what the pack gives and what cools it, and click OK."),
            en("Click Battery Cells, pick the cells and choose what they are."),
            en("Click Compute. Results shows the time to the end, the warmest cell, a table of the cells, curves over time and the temperatures on the cells."),
            en("For the heat between the cells and in their holder add Steady Heat or Heat over Time and choose this study under Heated by the losses of."),
        ],
        inputs: &[
            en("Cells beside each other: they share the current. The cells are taken row by row in their order; the rows follow each other in series."),
            en("Joint, rail and link: resistances of the welds of a cell, of the strip from one cell to the next beside it, and between two rows. With a rail the cells near the ends of a row carry more."),
            en("The pack gives: a rate, a current, a power, or a table of current or power over time, for a flight or a drive. Less than 0 charges. Two rows at one time are a jump. Again and again repeats the table."),
            en("Ends after: it ends sooner when a cell reaches its lowest or highest voltage, or is empty or full."),
            en("Cooled by: a film coefficient on the whole drawn skin of each cell, or the resistance from the skin of a cell to a plate. Still air has about 5 to 10 W/(m²·K), blown air 20 to 100."),
            en("Heat the coolant carries off: its flow in kg/s times its heat capacity in J/(kg·K). The coolant then gets warmer from cell to cell, in their order."),
        ],
        creates: en("Battery Pack.n with its cells, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("Each cell is an equivalent circuit: an open voltage and resistances over charge and temperature. Heat comes from the resistances and, where a value was given, from the entropy. A cell has two temperatures, inside and skin; heat between cells is not in this study. The cells of the library are single makes measured new, told with their source: for a decision use values of your own cell. Ageing, a current that settles at a held voltage and electronics that balance cells are left out."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, BATTERY_PACK); forms::battery::pack -> kangal_battery::run", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_battery_cells",
        summary: en("Says which bodies are the cells of a battery and what they are."),
        when: en("Once in each Battery Pack or Battery Safety study."),
        steps: &[
            en("Pick a face of each cell in the order of the current, or pick nothing: then all bodies are cells."),
            en("Choose a cell of the library, or one of your own by a table or by a measured discharge, and click OK."),
        ],
        inputs: &[
            en("By a table: charge in %, temperature in °C, open voltage in V, resistance at once in mohm, further resistance after a while in mohm, that while in s, and how the open voltage changes with the temperature in mV/K (0 when not known). At least two charges for each temperature; between the rows it is straight. Cell Layers gives such a table."),
            en("By a measured discharge: time in s, current in A (more than 0 discharges) and voltage in V. The constants are fitted to it. It needs pulses or rests: at one steady current resistance and open voltage cannot be told apart."),
            en("Heat a cell takes up: its mass times about 1000 J/(kg·K). Inside to its skin: the middle of the cell is so much warmer for each watt."),
            en("A weak cell: the cell of this number has other values than the rest, to see what one bad cell does."),
        ],
        creates: en("Battery Cells.n in the loads of the study; one undo step."),
        shortcuts: NONE,
        tips: en("The study warns when a drawn cell has another volume than the cell chosen, and when the cells leave the temperatures or charges their values were measured at."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); forms::battery::asked", FILES, "Study::loads (Load::Form, Item::rows)"),
    },
];

pub(super) const SAFETY: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_battery_safety",
    summary: en("Adds a study of what happens when a cell of a battery gets so hot that its own reactions heat it further, and whether that spreads."),
    when: en("While you lay out a battery, to find a spacing or a barrier that keeps the heat of one failing cell from the others, before you test it."),
    steps: &[
        en("Draw the cells in their places."),
        en("Click Battery Safety, say which cell fails and what lies between the cells, and click OK."),
        en("Click Battery Cells, pick the cells and choose what they are."),
        en("Click Compute. Results says whether it spreads, when each cell runs away, how hot those that held got, and how little heat may pass for it to stop."),
    ],
    inputs: &[
        en("It begins with one cell that a heater warms until it runs away, or with all cells in an oven at the temperature around."),
        en("Heat a cell sets free: with 0 the larger of the heat of its reactions as measured in a calorimeter and the electric energy in it. Type a measured value when you have one."),
        en("Between the cells: air, through which they also radiate, or a barrier of a conductivity you give that fills the gap and stops radiation. A barrier that melts or burns is not told apart."),
        en("The gaps are taken from the drawn bodies: round cells along one axis of the assembly, or blocks."),
    ],
    creates: en("Battery Safety.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("It is computed three times: as given, and with a third more and a third less heat. Take only a layout that holds with more. Hot gas, particles, fire and currents from the cells beside are not in it, and they do carry heat past barriers: a layout that fails here will hardly hold, one that holds here still needs a test. The reactions are published ones for graphite and cobalt oxide."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, BATTERY_SAFETY); forms::battery::safety -> kangal_battery::runaway", FILES, "Analysis::studies (analysis::Study)"),
}];
