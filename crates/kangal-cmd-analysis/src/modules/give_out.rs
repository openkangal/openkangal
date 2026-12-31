// SPDX-License-Identifier: AGPL-3.0-or-later
//! Give Out a Model (docs/design/exchanged-models.md, "Giving out").

use crate::commands::give_out::GiveOut;
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

const ID: &str = "ana_give_out";

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new(ID)
            .on(ANA)
            .create(|_| Box::new(GiveOut::default())),
    );
    r.item("tb_ana_solution", 74, ID);
    r.strings(TEXT);
    r.help(HELP);
    r.icons(&[(ID, ICON)]);
}

/// A box with a curve in it, and the way out.
const ICON: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.08, 0.2), (0.6, 0.2), (0.6, 0.86), (0.08, 0.86)]),
    Stroke::Line(
        Accent,
        &[(0.16, 0.74), (0.22, 0.54), (0.32, 0.42), (0.52, 0.36)],
    ),
    Stroke::Arrow(Plain, (0.6, 0.54), (0.94, 0.54)),
];

const TEXT: &[(&str, &str, &str)] = &[
    (ID, "Give Out a Model", ""),
    (
        "prompt_ana_give_out",
        "Look at what is told of the model, then OK: it asks where the file goes",
        "",
    ),
    ("f_ana_give_form", "Exchange standard", ""),
    ("ana_give_two", "FMI 2.0", ""),
    ("ana_give_three", "FMI 3.0", ""),
    ("f_ana_give_systems", "Runs on", ""),
    ("f_ana_give_name", "Name", ""),
    ("f_ana_give_most", "Largest power (W)", ""),
    ("f_ana_give_said", "Told with it", ""),
    ("f_ana_give_terms", "Terms of the model", ""),
    (
        "err_ana_give_none",
        "Compute a Fast Warmth study first: that is what can be given out",
        "",
    ),
    (
        "err_ana_give_power",
        "How much heat went into the part in the run it learned from is not known: compute that \
         run and this study again",
        "",
    ),
    (
        "err_ana_give_error",
        "The told error is more than the study allows: such a model is not given out",
        "",
    ),
    (
        "err_ana_give_no_library",
        "No system: beside this program there is no library that could run the model elsewhere. \
         The released program for the desktop brings it; a browser has none",
        "",
    ),
    ("err_ana_give_name", "Give the model a name", ""),
    (
        "err_ana_give_failed",
        "The model could not be written; the log says why",
        "",
    ),
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: ID,
    summary: en("Writes a fast model as a file that other programs run, by the open standard for the exchange of models."),
    when: en("When a simulation of a whole machine, of its control or of its electronics is to know how warm a part gets, and another program does that simulation."),
    steps: &[
        en("Compute a Fast Warmth study whose told error is within the one allowed."),
        en("Click Give Out a Model and look at Runs on: the systems the file will hold a library for."),
        en("Choose the version the other program reads, click OK and choose where the file goes."),
        en("There lead the heat to the input power, in W. The model gives the rise and the temperature of the warmest place, in K."),
    ],
    inputs: &[
        en("Study: asked for only when several can be given out."),
        en("Exchange standard: 2.0 or 3.0. Both hold the same model; 2.0 has no name for computers with ARM processors."),
        en("Name: also that of the library, where signs a library cannot have become underscores."),
        en("Largest power: the range told with the input. It begins at the power of the learned run; more than that is said in the description."),
        en("More: the author, and the terms you give the model out under."),
    ],
    creates: en("One .fmu file: the description, the resistances and times, and a library for each system. The document does not change."),
    shortcuts: NONE,
    tips: en("The model steps exactly, however far apart the exchanges are, as long as the power is held between them. The library in the file stays under the licence of this program, with a permission that leaves your model and what you join it to under your own terms; the notice, the licence and the address of the source are in the file and must stay in it. The model holds only for the cooling, materials and contacts it was taught with."),
    dev: dev("commands::give_out::GiveOut -> kangal_packed::giving::Warming::packed; kangal_given_out runs it elsewhere", &["crates/kangal-cmd-analysis/src/commands/give_out.rs", "crates/kangal-packed/src/giving/mod.rs", "crates/kangal-given-out/src/lib.rs", "docs/design/exchanged-models.md"], "FileRequest::Export"),
}];
