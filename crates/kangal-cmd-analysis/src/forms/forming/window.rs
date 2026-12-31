// SPDX-License-Identifier: AGPL-3.0-or-later
//! Forming study and Blank Estimate in the window: commands, help and icons.
//! Their words are in `words.rs`.

use super::blank::BlankEngine;
use super::words::{BLANK_TEXT, TEXT};
use super::FormingEngine;
use crate::analysis::{BLANK_ESTIMATE, FORMING};
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &FORMING,
    engine: Engine::Own(&FormingEngine),
    entries: None,
    create: |_| study(&FORMING),
    loads: &[
        |_| load(FORMING.loads[0]),
        |_| load(FORMING.loads[1]),
        |_| load(FORMING.loads[2]),
        |_| load(FORMING.loads[3]),
        |_| load(FORMING.loads[4]),
        |_| load(FORMING.loads[5]),
        |_| load(FORMING.loads[6]),
    ],
    group: "tb_ana_forming",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_forming", CASE),
        ("ana_forming_blank", BLANK),
        ("ana_forming_punch", PUNCH),
        ("ana_forming_die", DIE),
        ("ana_forming_holder", HOLDER),
        ("ana_forming_mirror", MIRROR),
        ("ana_forming_bead", BEAD),
        ("ana_forming_cut", CUT),
    ],
};

pub(in crate::forms) static BLANK_WINDOW: Window = Window {
    form: &BLANK_ESTIMATE,
    engine: Engine::Own(&BlankEngine),
    entries: None,
    create: |_| study(&BLANK_ESTIMATE),
    loads: &[|_| load(BLANK_ESTIMATE.loads[0])],
    group: "tb_ana_blank",
    texts: BLANK_TEXT,
    help: BLANK_HELP,
    icons: &[("ana_case_blank", ESTIMATE), ("ana_formed_faces", FORMED)],
};

/// The outline of a punch from above, down to its end.
const TOOL: &[(f32, f32)] = &[(0.34, 0.08), (0.66, 0.08), (0.66, 0.46), (0.34, 0.46)];
const DIE_LEFT: &[(f32, f32)] = &[(0.04, 0.54), (0.26, 0.54), (0.26, 0.92), (0.04, 0.92)];
const DIE_RIGHT: &[(f32, f32)] = &[(0.74, 0.54), (0.96, 0.54), (0.96, 0.92), (0.74, 0.92)];
const HAT: &[(f32, f32)] = &[
    (0.02, 0.48),
    (0.24, 0.48),
    (0.32, 0.56),
    (0.32, 0.78),
    (0.68, 0.78),
    (0.68, 0.56),
    (0.76, 0.48),
    (0.98, 0.48),
];

/// A punch that draws a sheet into a die.
const CASE: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.4, 0.08), (0.6, 0.08), (0.6, 0.7), (0.4, 0.7)]),
    Stroke::Closed(Plain, DIE_LEFT),
    Stroke::Closed(Plain, DIE_RIGHT),
    Stroke::Line(Accent, HAT),
];

const BLANK: &[Stroke] = &[
    Stroke::Closed(
        Accent,
        &[(0.04, 0.6), (0.36, 0.36), (0.96, 0.36), (0.64, 0.6)],
    ),
    Stroke::Line(Accent, &[(0.04, 0.6), (0.04, 0.68), (0.64, 0.68)]),
    Stroke::Line(Accent, &[(0.64, 0.68), (0.96, 0.44), (0.96, 0.36)]),
];

const PUNCH: &[Stroke] = &[
    Stroke::Closed(Accent, TOOL),
    Stroke::Line(Plain, &[(0.04, 0.88), (0.96, 0.88)]),
    Stroke::Arrow(Accent, (0.5, 0.5), (0.5, 0.84)),
];

const DIE: &[Stroke] = &[
    Stroke::Closed(Accent, DIE_LEFT),
    Stroke::Closed(Accent, DIE_RIGHT),
    Stroke::Line(Plain, &[(0.04, 0.44), (0.96, 0.44)]),
];

const HOLDER: &[Stroke] = &[
    Stroke::Closed(
        Accent,
        &[(0.04, 0.34), (0.26, 0.34), (0.26, 0.46), (0.04, 0.46)],
    ),
    Stroke::Closed(
        Accent,
        &[(0.74, 0.34), (0.96, 0.34), (0.96, 0.46), (0.74, 0.46)],
    ),
    Stroke::Line(Plain, &[(0.04, 0.52), (0.96, 0.52)]),
    Stroke::Arrow(Accent, (0.15, 0.06), (0.15, 0.32)),
    Stroke::Arrow(Accent, (0.85, 0.06), (0.85, 0.32)),
    Stroke::Closed(
        Plain,
        &[(0.04, 0.6), (0.26, 0.6), (0.26, 0.92), (0.04, 0.92)],
    ),
    Stroke::Closed(
        Plain,
        &[(0.74, 0.6), (0.96, 0.6), (0.96, 0.92), (0.74, 0.92)],
    ),
];

const MIRROR: &[Stroke] = &[
    Stroke::Line(Accent, &[(0.5, 0.06), (0.5, 0.94)]),
    Stroke::Closed(Plain, &[(0.5, 0.3), (0.92, 0.3), (0.92, 0.7), (0.5, 0.7)]),
    Stroke::Dot(Accent, (0.3, 0.3), 0.03),
    Stroke::Dot(Accent, (0.14, 0.3), 0.03),
    Stroke::Dot(Accent, (0.08, 0.5), 0.03),
    Stroke::Dot(Accent, (0.14, 0.7), 0.03),
    Stroke::Dot(Accent, (0.3, 0.7), 0.03),
];

/// A sheet bent over a bead, held against the pull.
const BEAD: &[Stroke] = &[
    Stroke::Line(
        Accent,
        &[
            (0.04, 0.6),
            (0.3, 0.6),
            (0.38, 0.4),
            (0.5, 0.32),
            (0.62, 0.4),
            (0.7, 0.6),
            (0.96, 0.6),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.04, 0.72),
            (0.36, 0.72),
            (0.5, 0.46),
            (0.64, 0.72),
            (0.96, 0.72),
        ],
    ),
    Stroke::Arrow(Plain, (0.66, 0.88), (0.94, 0.88)),
];

/// The outline of a part cut out of a sheet.
const CUT: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.06, 0.14), (0.94, 0.14), (0.94, 0.86), (0.06, 0.86)],
    ),
    Stroke::Closed(
        Accent,
        &[
            (0.24, 0.3),
            (0.62, 0.3),
            (0.78, 0.5),
            (0.62, 0.7),
            (0.24, 0.7),
        ],
    ),
];

/// A formed part above the blank it comes from.
const ESTIMATE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.14, 0.3),
            (0.3, 0.3),
            (0.34, 0.08),
            (0.66, 0.08),
            (0.7, 0.3),
            (0.86, 0.3),
        ],
    ),
    Stroke::Arrow(Accent, (0.5, 0.2), (0.5, 0.56)),
    Stroke::Closed(
        Accent,
        &[(0.04, 0.88), (0.26, 0.64), (0.96, 0.64), (0.74, 0.88)],
    ),
];

const FORMED: &[Stroke] = &[
    Stroke::Line(
        Accent,
        &[
            (0.04, 0.7),
            (0.24, 0.7),
            (0.3, 0.3),
            (0.7, 0.3),
            (0.76, 0.7),
            (0.96, 0.7),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.04, 0.8),
            (0.32, 0.8),
            (0.38, 0.4),
            (0.62, 0.4),
            (0.68, 0.8),
            (0.96, 0.8),
        ],
    ),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/forming.rs",
    "crates/kangal-cmd-analysis/src/forms/forming/mod.rs",
    "crates/kangal-forming/src/study.rs",
    "crates/kangal-forming/src/flatten.rs",
];
const ON_FACES: &str = "commands::analysis_supports::OnFaces (What::Load(Load::Form))";
const LOADS: &str = "Study::loads (Load::Form)";

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_forming",
        summary: en("Adds a case that presses a flat sheet into its shape between a punch, a die and a blank holder, trims it and takes it out of the tools."),
        when: en("To see before the tools are made whether a sheet tears, how thin it gets, where it wrinkles, what the punch must push, and how far the part springs back."),
        steps: &[
            en("Put the flat sheet and the tools into a product, each a part of its own, and start an analysis of it."),
            en("Click Forming, type the stroke, the holder force and the friction, and click OK."),
            en("Click Blank and pick one flat side of the sheet; then Punch and Die, and pick the faces of them that touch the sheet, their rounded edges too; with a holder also Blank Holder."),
            en("Click Compute. Go through the steps in the picture; the last one is the part out of its tools."),
        ],
        inputs: &[
            en("Stroke: how far the punch goes from its first touch. The tools need not stand at the sheet: they are brought there along the way of the punch."),
            en("Holder force: on the piece that is drawn; of a quarter with symmetry, a quarter of the force."),
            en("Friction: the same for all tools; oiled steel about 0.1."),
            en("Element size: 0 takes about 2500 triangles. A rounded edge needs about four of them around it."),
            en("Yields: Alike in all directions; after Hill (1948) from three r-values; after Barlat (2003) from strengths and r-values, for aluminium."),
            en("Rolling direction: the angle from X of the product (Y, when the sheet faces X)."),
            en("r-values along, at 45° and across the rolling direction: strain of the width over strain of the thickness of a strip that is pulled."),
            en("Strengths over that along the rolling direction: at 45°, across, and pulled both ways; and the strain across over that along when pulled both ways."),
            en("Limit where the sheet cannot get narrower: the measured strain; 0 estimates it from the hardening."),
            en("Take out of the tools, and Cut off above: what did not get this deep is cut off first; 0 cuts nothing."),
            en("Sinks under its weight first: the blank sags onto the die, or onto the blank holder when its weight points against the punch, before the press comes."),
            en("Correct the tools for springback: forms the sheet again and again and moves the faces of the last tools by what the part misses, up to the rounds given or until it lies within what is allowed. Each round takes as long as one computation, and one more is needed to know its noise."),
            en("Shapes kept on the way, and the speed of the punch in the computation: faster than a press, to save time; the case says when it was too fast."),
        ],
        creates: en("Forming.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The material needs its stress-strain curve: Material from Test makes one from a measured table. A quarter of a symmetric part takes a quarter of the time: cut the sheet and add Blank Symmetry. More than one press: give the tools of each their number; the sheet goes on with what it went through. Tool Correction in the picture shows how far the faces of corrected tools lie off the drawn ones, and Bend Against Warping puts the sheet as they close on it into the part of the blank, for the tool maker. Tools do not bend, and the sheet does not warm up."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, FORMING); forms::forming -> kangal_forming::form", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_forming_blank",
        summary: en("Says which body is the flat sheet."),
        when: en("Once in every Forming study."),
        steps: &[en("Click one flat side of the sheet and click OK.")],
        inputs: &[
            en("Case: which forming case it goes into; asked for only when there are several."),
            en("Faces: one side of the sheet. Its thickness is measured to the other side."),
        ],
        creates: en("Blank.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The sheet may have holes. Its material is the one that is formed; those of the tools do not matter."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
    ToolHelp {
        id: "ana_forming_punch",
        summary: en("Says which faces push the sheet."),
        when: en("Once in every Forming study."),
        steps: &[en("Click the end of the punch, its rounded edge and its side, and click OK.")],
        inputs: &[
            en("Case: which forming case it goes into; asked for only when there are several."),
            en("Faces: all that may touch the sheet. The end says which way the punch goes: straight through the sheet. In a later press it may come from the other side."),
            en("Press: 1 for the first; a sheet that is drawn in several steps has a Punch and a Die for each number."),
            en("Stroke: 0 takes that of the study. Each stroke counts from the first touch of the sheet as it is then."),
            en("Let the sheet go before it: from the second press on; off when it stays clamped between them."),
            en("Friction of its own: when it is oiled or coated in another way than the other tools."),
        ],
        creates: en("Punch.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The sheet passes through faces that were not picked."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
    ToolHelp {
        id: "ana_forming_die",
        summary: en("Says which faces the sheet is drawn over or into."),
        when: en("Once in every Forming study."),
        steps: &[en("Click the flat ring, the rounded edge and the wall of the die, and click OK.")],
        inputs: &[
            en("Case: which forming case it goes into; asked for only when there are several."),
            en("Faces: all that may touch the sheet, on one or more bodies. The die stands still."),
            en("Press, and friction of its own: as for the Punch."),
        ],
        creates: en("Die.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The gap between punch and die should be a little wider than the sheet is thick: it gets thicker towards its rim."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
    ToolHelp {
        id: "ana_forming_holder",
        summary: en("Says which faces press the rim of the sheet against the die."),
        when: en("When the rim would wrinkle on its way into the die."),
        steps: &[en("Click the face of the holder that lies on the sheet and click OK.")],
        inputs: &[
            en("Case: which forming case it goes into; asked for only when there are several."),
            en("Faces: those that touch the sheet."),
            en("Force: that of the study, one of its own, or a table over the depth of the punch in its press, straight between the rows."),
            en("Press, and friction of its own: as for the Punch."),
        ],
        creates: en("Blank Holder.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Too little force lets the rim wrinkle, too much tears the sheet at the punch."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
    ToolHelp {
        id: "ana_forming_mirror",
        summary: en("Says where the sheet was cut to compute only a part of it."),
        when: en("When sheet and tools are symmetric: half or a quarter gives the same answer sooner."),
        steps: &[en("Cut the sheet along its symmetry planes, click the cut faces and click OK.")],
        inputs: &[
            en("Case: which forming case it goes into; asked for only when there are several."),
            en("Faces: flat ones of the rim, square to the sheet."),
        ],
        creates: en("Blank Symmetry.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The tools may stay whole. The rolling direction must be symmetric too: along or across the cut."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
    ToolHelp {
        id: "ana_forming_bead",
        summary: en("Brakes the sheet along a line on its way into the die, as a bead in the blank holder does."),
        when: en("When the holder alone lets too much of the sheet run in, or more on one side than on the other."),
        steps: &[
            en("Click a face whose outline is the line of the bead, or choose Typed points and give them."),
            en("Type the radius of the bead, or what it holds with if that is known, and click OK."),
        ],
        inputs: &[
            en("Case: which forming case it goes into; asked for only when there are several."),
            en("Line: the outermost edge of the picked faces, or typed points of the product. Seen along the punch; its height does not matter."),
            en("As a round bead: the force follows from its radius, by bending the sheet six times and by the friction of the study. What comes out of it is harder, and that is followed too."),
            en("With a known force: N on each mm of the line, square to it, as measured."),
            en("Lifts the holder with: N on each mm; it is taken from the force of the blank holder. 0 when not known."),
            en("Press: the number of the press it belongs to."),
        ],
        creates: en("Draw Bead.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The bead need not be modelled: leave it out of the picked faces of die and holder. A force above what the sheet carries is refused, for it would tear in the bead."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
    ToolHelp {
        id: "ana_forming_cut",
        summary: en("Cuts the sheet along a closed line after a press."),
        when: en("To trim a drawn part to its outline, or to cut a hole, before it springs back or goes to the next press."),
        steps: &[
            en("Click faces whose outline is the line of the cut, for example the finished part, or choose Typed points and give them."),
            en("Say what stays, and click OK."),
        ],
        inputs: &[
            en("Case: which forming case it goes into; asked for only when there are several."),
            en("Line: the outermost edge of the picked faces, or typed points of the product; it is closed by itself and falls onto the sheet along the way of the punch."),
            en("Stays: what lies inside, or what lies outside, for a hole."),
            en("Press: after which press it is cut."),
        ],
        creates: en("Trim Line.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The triangles are cut at the line, so the outline is as drawn. Of what stays only the largest piece goes on. A line along a wall that stands the way of the punch is refused: cut above a depth instead."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
];

const BLANK_HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_blank",
        summary: en("Adds a case that lays a formed sheet flat in one step: the outline of the blank it takes, and roughly how thin it gets."),
        when: en("At the start, when only the finished part is there: for the size and price of the blank, and to see early what cannot be drawn."),
        steps: &[
            en("Draw the formed part and give it a material with a stress-strain curve."),
            en("Click Blank Estimate, type the thickness of the sheet and choose the direction it is drawn along, and click OK."),
            en("Click Formed Faces, pick all faces of one side of the sheet, and click Compute."),
        ],
        inputs: &[
            en("Sheet thickness: that of the blank."),
            en("Drawn along: X, Y or Z of the part; the outline lies square to it."),
            en("Element size: 0 takes about 2500 triangles."),
            en("Mean r-value: strain of the width over strain of the thickness of a strip that is pulled; 1 when not known."),
            en("Limit where the sheet cannot get narrower: the measured strain; 0 estimates it from the hardening."),
        ],
        creates: en("Blank Estimate.n with its loads, solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The second step of the picture is the blank. Friction, bending and the holder are left out, so the true part is thinner at the punch; a Forming study looks at them. For parts that are only bent, the flat pattern of the sheet metal tools is exact."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, BLANK_ESTIMATE); forms::forming::blank -> kangal_forming::flatten", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_formed_faces",
        summary: en("Says which faces are the formed sheet."),
        when: en("Once in every Blank Estimate."),
        steps: &[en("Click all faces of one side of the sheet and click OK.")],
        inputs: &[
            en("Case: which estimate it goes into; asked for only when there are several."),
            en("Faces: of one side, hanging together. Not those of the cut rim, and not the other side."),
        ],
        creates: en("Formed Faces.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Holes in the part become holes in the blank; those cut after the drawing are better left out of the part."),
        dev: dev(ON_FACES, FILES, LOADS),
    },
];
