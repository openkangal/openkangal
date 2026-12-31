// SPDX-License-Identifier: AGPL-3.0-or-later
//! Printing study in the window: its commands, words, help and icons.

use super::PrintingEngine;
use crate::analysis::PRINTING;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &PRINTING,
    engine: Engine::Mesh(&PrintingEngine),
    entries: None,
    create: |_| study(&PRINTING),
    loads: &[
        |_| load(PRINTING.loads[0]),
        |_| load(PRINTING.loads[1]),
        |_| load(PRINTING.loads[2]),
    ],
    group: "tb_ana_printing",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_printing", CASE),
        ("ana_printing_kept", KEPT),
        ("ana_printing_fits", FITS),
        ("ana_printing_supports", DRAWN),
    ],
};

/// Layers on a plate; the upper ones have pulled their ends up.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.04, 0.88), (0.96, 0.88)]),
    Stroke::Line(Plain, &[(0.16, 0.76), (0.84, 0.76)]),
    Stroke::Line(Plain, &[(0.16, 0.64), (0.84, 0.64)]),
    Stroke::Line(
        Accent,
        &[
            (0.12, 0.42),
            (0.3, 0.5),
            (0.5, 0.53),
            (0.7, 0.5),
            (0.88, 0.42),
        ],
    ),
    Stroke::Arrow(Accent, (0.5, 0.06), (0.5, 0.4)),
];

/// A foot that stays on its plate while the saw comes from the side.
const KEPT: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.04, 0.88), (0.96, 0.88)]),
    Stroke::Closed(
        Plain,
        &[
            (0.1, 0.2),
            (0.9, 0.2),
            (0.9, 0.4),
            (0.38, 0.4),
            (0.38, 0.86),
            (0.1, 0.86),
        ],
    ),
    Stroke::Line(Accent, &[(0.1, 0.86), (0.38, 0.86)]),
    Stroke::Arrow(Accent, (0.94, 0.72), (0.48, 0.72)),
];

/// A face that lies where it is wanted.
const FITS: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.04, 0.88), (0.96, 0.88)]),
    Stroke::Line(Plain, &[(0.14, 0.88), (0.14, 0.4)]),
    Stroke::Line(Plain, &[(0.86, 0.88), (0.86, 0.4)]),
    Stroke::Line(Accent, &[(0.14, 0.4), (0.86, 0.4)]),
    Stroke::Line(Accent, &[(0.36, 0.2), (0.46, 0.3), (0.68, 0.06)]),
];

/// A table with a block under its free end.
const DRAWN: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.04, 0.88), (0.96, 0.88)]),
    Stroke::Line(
        Plain,
        &[
            (0.14, 0.88),
            (0.14, 0.2),
            (0.9, 0.2),
            (0.9, 0.36),
            (0.3, 0.36),
            (0.3, 0.88),
        ],
    ),
    Stroke::Closed(
        Accent,
        &[(0.56, 0.4), (0.86, 0.4), (0.86, 0.88), (0.56, 0.88)],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_printing", "Printing", ""),
    (
        "prompt_ana_case_printing",
        "Say which way up it is printed, then OK",
        "",
    ),
    (
        "map_ask_printing",
        "How does a part warp when it is printed, which stresses stay in it, and where does it get too hot?",
        "",
    ),
    ("tb_ana_printing", "PRINTING", ""),
    ("ana_printing_kept", "Kept on Plate", ""),
    ("ana_printing_fits", "Faces That Fit", ""),
    ("ana_printing_supports", "Drawn Supports", ""),
    ("ana_printing_bend", "Way to the shape to print", ""),
    ("ana_printing_yielded", "Plastic strain", ""),
    ("ana_printing_tracks", "Strains along and across the tracks", ""),
    ("f_ana_printing_along_track", "Shrinks along the tracks (0.01: 1 %)", ""),
    ("f_ana_printing_across_track", "Shrinks across the tracks", ""),
    ("f_ana_printing_first_track", "Tracks of the first layer, from x of the printer", ""),
    ("f_ana_printing_turn", "Each layer turned by", ""),
    ("f_ana_printing_heat_pulls", "This heat goes into the stresses", ""),
    ("f_ana_printing_cut", "Off the plate", ""),
    ("ana_printing_cut_at_once", "Plate and supports at once", ""),
    ("ana_printing_cut_supports", "Supports first, then the plate", ""),
    ("ana_printing_cut_plate", "Plate first, then the supports", ""),
    ("f_ana_printing_blade", "The plate is cut from", ""),
    ("ana_printing_blade_x", "The low end of x of the printer", ""),
    ("ana_printing_blade_minus_x", "The high end of x", ""),
    ("ana_printing_blade_y", "The low end of y", ""),
    ("ana_printing_blade_minus_y", "The high end of y", ""),
    ("ana_printing_blade_everywhere", "Everywhere at once", ""),
    ("f_ana_printing_cuts", "In so many cuts", ""),
    ("f_ana_printing_oven", "Oven after printing", ""),
    ("ana_printing_oven_none", "None", ""),
    ("ana_printing_oven_held", "One temperature", ""),
    ("ana_printing_oven_table", "A table over time", ""),
    ("f_ana_printing_oven_warmth", "Temperature of the oven", ""),
    ("f_ana_printing_oven_time", "Held for", ""),
    ("f_ana_printing_oven_when", "In the oven", ""),
    ("ana_printing_oven_before", "On its plate, before the cut", ""),
    ("ana_printing_oven_after", "Cut off, after the cut", ""),
    ("f_ana_course_oven", "Oven, h and \u{b0}C", ""),
    ("f_ana_course_oven_chart", "Temperature of the oven", ""),
    ("f_ana_course_oven_from", "Temperature of the oven from", ""),
    ("f_ana_printing_powder", "Powder, solid share (0 to 1)", ""),
    ("f_ana_printing_most_yield", "Plastic strain it bears (0: of its material)", ""),
    ("ana_printing_rise", "Highest rise of a layer over the powder (1: the blade hits)", ""),
    ("ana_printing_most_yielded", "Largest plastic strain", ""),
    ("f_ana_printing_rises_chart", "Rise of each layer over the powder", ""),
    ("ana_axis_printing_rise", "Rise over the powder", ""),
    ("f_ana_printing_rounds", "Bend it against its warping", ""),
    (
        "f_ana_printing_rounds_limit",
        "Until it is off by (0: a tenth of a cube)",
        "",
    ),
    ("f_ana_printing_rounds_most", "Rounds at most", ""),
    ("f_ana_printing_rounds_factor", "Taken away in a round, times", ""),
    ("f_ana_printing_rounds_chart", "Off after each round", ""),
    ("ana_axis_printing_round", "Round", ""),
    ("ana_axis_printing_left", "Off by", ""),
    ("ana_printing_left", "Left after bending it in rounds", ""),
    (
        "err_ana_no_printing_case",
        "Add a Printing study first",
        "",
    ),
    ("f_ana_printing_up", "Way up", ""),
    ("ana_printing_z", "+Z", ""),
    ("ana_printing_minus_z", "-Z", ""),
    ("ana_printing_x", "+X", ""),
    ("ana_printing_minus_x", "-X", ""),
    ("ana_printing_y", "+Y", ""),
    ("ana_printing_minus_y", "-Y", ""),
    ("ana_printing_turned", "Turned by two angles", ""),
    ("f_ana_printing_lean", "Leaning from Z towards X", ""),
    ("f_ana_printing_round", "Then turned about Z", ""),
    (
        "f_ana_printing_cell",
        "Size of the cubes (0: found)",
        "",
    ),
    ("f_ana_printing_given", "A layer shrinks by", ""),
    ("ana_printing_strain", "A strain from a test piece", ""),
    ("ana_printing_cooling", "Cooling once it is firm", ""),
    (
        "f_ana_printing_along_x",
        "Shrinks along x of the printer (0.01: 1 %)",
        "",
    ),
    (
        "f_ana_printing_along_y",
        "Shrinks along y of the printer",
        "",
    ),
    (
        "f_ana_printing_found_cell",
        "Found with cubes of (0: not known)",
        "",
    ),
    ("f_ana_printing_firm", "Firm below", ""),
    ("f_ana_printing_yields", "The material yields", ""),
    ("f_ana_printing_supports", "Supports", ""),
    (
        "f_ana_printing_overhang",
        "Under what is flatter than",
        "",
    ),
    (
        "f_ana_printing_share",
        "Supports filled by (0 to 1)",
        "",
    ),
    ("f_ana_printing_layer", "Height of a layer", ""),
    ("f_ana_printing_speed", "Laid down in an hour, cm\u{b3}", ""),
    ("f_ana_printing_pause", "Between two layers", ""),
    ("f_ana_printing_room", "Room of the printer", ""),
    ("f_ana_printing_warm", "Look for hot places", ""),
    (
        "f_ana_printing_power",
        "Heat that goes into the part",
        "",
    ),
    ("f_ana_printing_plate", "Plate", ""),
    ("f_ana_printing_film", "Heat off its free sides", ""),
    ("f_ana_printing_shines", "They radiate, 0 to 1 (0: not counted)", ""),
    (
        "f_ana_printing_limit",
        "Too hot for the next layer above",
        "",
    ),
    (
        "f_ana_printing_pictures",
        "Pictures while it is built",
        "",
    ),
    ("f_ana_printing_rate", "Printer, cost of an hour", ""),
    ("f_ana_printing_price", "Material, cost of a kg", ""),
    ("ana_printing_warp", "Largest warping", ""),
    (
        "ana_printing_residual",
        "Largest residual stress (von Mises)",
        "",
    ),
    (
        "ana_printing_on_plate",
        "Largest stress while on the plate",
        "",
    ),
    (
        "ana_printing_hottest",
        "Hottest place when the next layer comes",
        "",
    ),
    ("ana_printing_time", "Printing time", ""),
    ("ana_printing_mass", "Mass with its supports", ""),
    ("ana_printing_support", "Material in the supports", ""),
    ("ana_printing_cost", "Printer and material", ""),
    (
        "ana_printing_warmth",
        "Temperature when the next layer comes",
        "",
    ),
    ("f_ana_printing_build", "The build", ""),
    ("ana_col_printing_height", "Height", ""),
    ("ana_col_printing_moved", "Largest way", ""),
    ("ana_col_printing_stress", "Largest stress", ""),
    (
        "f_ana_printing_warmth_chart",
        "Warmest place of each layer",
        "",
    ),
    ("ana_axis_printing_warmth", "Temperature", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/printing.rs",
    "crates/kangal-cmd-analysis/src/forms/printing/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/printing/process.rs",
    "crates/kangal-additive/src/build.rs",
    "crates/kangal-additive/src/release.rs",
    "crates/kangal-additive/src/oven.rs",
    "crates/kangal-additive/src/heat.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_printing",
        summary: en("Adds a case that builds a part layer by layer on a plate and cuts it off: how it warps, which stresses stay in it, where it gets too hot, where the blade may hit it or it may crack, and what it takes in time and money."),
        when: en("Before a part is printed in metal powder or from filament: to choose the way up, the supports and the waiting time between layers, and to know the stresses it starts its life with."),
        steps: &[
            en("Click Printing, choose the way up, and click OK."),
            en("If the part is cut off everywhere but at one end, click Kept on Plate and pick the faces that stay."),
            en("Click Compute. Results shows the part cut off; the table goes back to every state of the build."),
            en("Let a Static study or a Fatigue study take the residual stresses, or send the part bent the other way back with Bend Against Warping."),
        ],
        inputs: &[
            en("Way up: an axis of the part, or Z leant towards X and then turned about Z."),
            en("Size of the cubes: the part is built from cubes, one layer of them for several layers of the printer. 0 finds a size that takes a minute or so; three cubes should lie across the thinnest wall."),
            en("A layer shrinks by: the strain a layer would take if nothing held it, along x and y of the printer. Test Strip finds it from a printed strip and keeps the size of the cubes it was found with: the strain belongs to that size, and the results say when the study is computed with another. When you type another strain, set that size to 0. Or a strain along the tracks and another across them, with the angle of the first layer and by how much each one is turned: with 67 degrees both ways come out nearly alike, the difference counts for turns of 0, 90 and 180 degrees and for cubes of few layers. Or the cooling from the temperature at which the material gets firm, for plastics about where it stops flowing."),
            en("The material yields: stresses stop at its yield strength. Without it the warping can still be right after a fit, the stresses are too large."),
            en("Supports: stand under everything flatter than the angle, down to the plate or the part below, and count as much as they are filled."),
            en("Height of a layer, speed and waiting time: how long a layer takes, for the time, the cost and the heat."),
            en("This heat goes into the stresses: the heat is computed first, and each place grows and shrinks with its temperature from the one it was laid at until all is cold. The heat of the melting itself is in the strain of a layer and is not added again."),
            en("Off the plate: everything at once, or the supports or the plate first. The plate is then cut from one side in so many cuts. The order counts only where the material yields."),
            en("Oven after printing: one temperature for a time, or a table of hours and degrees; on the plate or cut off. The stresses go by the creep rate of the material, so the material has to say it."),
            en("Powder, solid share: loose powder lies this much thicker than the layer it becomes. A layer that rises over it meets the blade."),
            en("Plastic strain it bears: above it the part cracks. 0 takes the breaking strain of the material; when that is missing too, no word is said of cracks."),
            en("Bend it against its warping: the part is built, moved against what is off, and built again, until what is left is below the limit. Each round takes as long as the first build. The factor is 1; a smaller one helps where the rest jumps to and fro."),
            en("Printer, cost of an hour; material, cost of a kg: your own prices. While both are 0 no cost is given."),
            en("Heat that goes into the part: the power of the beam times the share the material takes in, or what the nozzle brings."),
            en("Heat off its free sides: into loose powder or still air it is small."),
            en("They radiate: the emissivity of the free sides into the room, a rough metal has 0.3 to 0.8. In the vacuum of an electron beam it is all there is: set the heat off the sides to 0 and the room to the temperature of the walls it sees. Above some 700 \u{b0}C it counts in gas too."),
        ],
        creates: en("Printing.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The usual strain of 0.01 with a yield strength of 630 MPa gives 85 % of the measured rise of a published bridge of nickel alloy 625. The result follows the yield strength closely, and that of a printed alloy is seldom that of the table: Test Strip fits the strain to a strip of your machine. Cubes hold many layers of the printer: the rise of one of them is that of the cubes by its share of their height. How much a layer shrinks upwards makes no stress and is left out. The temperature is what is left when the next layer comes, without the flash of the beam. Several bodies are printed one after the other, each by itself; one marked with Drawn Supports holds those it touches. The plate itself is rigid: it does not bend when it is unscrewed."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, PRINTING); forms::printing -> kangal_additive::{build, heat}", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_printing_kept",
        summary: en("Says which faces stay on the plate when the part is cut off."),
        when: en("For test pieces that are cut off all but one end, and for parts that are machined on their plate. Without it the part is cut off all round and lies as near to its wanted shape as it can."),
        steps: &[en("Click the faces on the plate that stay, and click OK.")],
        inputs: &[
            en("Case: which printing case it goes into; asked for only when there are several."),
            en("Faces: they keep the place the plate gives them."),
        ],
        creates: en("Kept on Plate.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The warping is then measured from the faces that stay. A part bent against its warping keeps them, and nothing of it goes below the plate."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_printing_fits",
        summary: en("Says which faces must come out right when the part is bent against its warping."),
        when: en("When only some faces have to fit, such as a flange or a bore, and the rest may stay a little off or is machined."),
        steps: &[
            en("Switch on Bend it against its warping in the printing study."),
            en("Click Faces That Fit, click the faces, and click OK."),
        ],
        inputs: &[
            en("Case: which printing case it goes into; asked for only when there are several."),
            en("Faces: the rounds go on until these are within the limit. Without any all faces count."),
        ],
        creates: en("Faces That Fit.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The whole skin is bent in any case. Points on the plate of a part that is kept there never count: they cannot go lower."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_printing_supports",
        summary: en("Says which bodies are supports that were drawn: they are built with the parts they touch and leave with the plate."),
        when: en("When the supports are drawn or made with Supports, and are to be computed as they are instead of as a filled room under what hangs."),
        steps: &[en("Click a face of each body that is a support, and click OK.")],
        inputs: &[
            en("Case: which printing case it goes into; asked for only when there are several."),
            en("Faces: any face of the body; the whole body is meant."),
        ],
        creates: en("Drawn Supports.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("What hangs and has no drawn support is still held up when Supports is on in the study. A support as thin as a cube counts by the share of the cube it fills. It shows no stresses of its own."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
];
