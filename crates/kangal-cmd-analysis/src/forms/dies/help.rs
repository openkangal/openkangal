// SPDX-License-Identifier: AGPL-3.0-or-later
//! Help of Dies and Screws and of Blown Sheet.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const ABOUT_DIES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/dies.rs",
    "crates/kangal-cmd-analysis/src/forms/dies/mod.rs",
    "crates/kangal-dies/src/lib.rs",
];
const ABOUT_BLOWN: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/blown_sheet.rs",
    "crates/kangal-cmd-analysis/src/forms/dies/blown.rs",
    "crates/kangal-dies/src/sheet.rs",
];

pub(super) const DIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_dies",
        summary: en("Adds a case that says by formula what pressure a melt or paste needs in a die, how outlets share it, what a screw carries and how hard a drawn thread pulls."),
        when: en("Before a die is drawn, or to check a flow study: the answer is there in a moment."),
        steps: &[
            en("Click Dies and Screws and choose what the melt goes through."),
            en("Choose the law of its viscosity and type its numbers, or add a Measured Flow Curve."),
            en("Type the sizes and what is known, click OK, then Compute."),
        ],
        inputs: &[
            en("Viscosity over the shear: K and n of a law of powers, with a yield stress for pastes; the viscosity at rest and the stress at which it is half of it for melts."),
            en("Section: round, a wide slot whose short walls do not count, or a rectangle that is solved with all four walls."),
            en("Density and heat capacity: only to tell by how much the loss warms the liquid."),
        ],
        creates: en("Dies and Screws.n with its loads, solution and sensors; one undo step. No body is needed."),
        shortcuts: NONE,
        tips: en("What is lost where the melt enters a channel is not in the formulas, nor that it slips along walls or remembers how it was stretched. How much a strand swells behind the die is not told."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, DIES); forms::dies -> kangal_dies", ABOUT_DIES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_die_outlets",
        summary: en("Lists the channels that lead from one room of a die to the outside."),
        when: en("In a Dies and Screws study of several outlets."),
        steps: &[en("Type a row for each outlet: bore or height, width, length; click OK.")],
        inputs: &[en("Outlets: with a width of 0 the first number is the bore of a round channel. Ten times as wide as high counts as a slot, less as a rectangle.")],
        creates: en("Outlets of a Die.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Outlets of several lists are fed from the same room."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", ABOUT_DIES, "Study::loads (Load::Form), Item::rows"),
    },
    ToolHelp {
        id: "ana_measured_flow",
        summary: en("Takes a flow curve from a rheometer: shear stress over the shear rate."),
        when: en("When the law of a melt or paste is not known but was measured."),
        steps: &[
            en("Type or paste the points by rising rate, and say what the rates are."),
            en("In the study choose the law through a measured flow curve."),
        ],
        inputs: &[
            en("The rates are: those at the wall, or 4Q/(\u{3c0}R\u{b3}) as a capillary tells them, which are corrected by the slope of the curve."),
            en("Points: rate in 1/s and stress in Pa, two rows at least."),
        ],
        creates: en("Measured Flow Curve.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The K and n found can be typed into a flow study with own values of the fluid."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", ABOUT_DIES, "Study::loads (Load::Form), Item::rows"),
    },
];

pub(super) const BLOWN: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_blown_sheet",
    summary: en("Adds a case that says by formula how thin a hot sheet gets in a cone or a trough, or what pressure a balloon of rubber takes."),
    when: en("To choose a sheet and the angle and corners of a mould before anything is drawn."),
    steps: &[
        en("Click Blown Sheet, choose the mould, type its sizes and the thickness of the sheet, and click OK."),
        en("Click Compute, then look at the thickness down the wall."),
    ],
    inputs: &[
        en("Cone: the angle between its wall and its axis, the radius of its mouth and at its end."),
        en("Trough: at least half as deep as wide; the corner at the floor is the thinnest place."),
        en("Balloon: two constants of the rubber, W = c1 (I1 - 3) + c2 (I2 - 3)."),
    ],
    creates: en("Blown Sheet.n with its solution and sensors; one undo step. No body is needed."),
    shortcuts: NONE,
    tips: en("The sheet is evenly thick where it is free and sticks where it touches. A plug that helps it down, a cold mould and a sheet that is not evenly warm are not counted."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, BLOWN_SHEET); forms::dies::blown -> kangal_dies", ABOUT_BLOWN, "Analysis::studies (analysis::Study)"),
}];
