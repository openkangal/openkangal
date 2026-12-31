// SPDX-License-Identifier: AGPL-3.0-or-later
//! Test Strip (docs/design/additive.md, "One's own printer").

use crate::commands::test_strip::TestStrip;
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

const ID: &str = "ana_test_strip";

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new(ID)
            .on(ANA)
            .create(|_| Box::new(TestStrip::default())),
    );
    r.item("tb_ana_printing", 60, ID);
    r.strings(TEXT);
    r.help(HELP);
    r.icons(&[(ID, ICON)]);
}

/// A strip cut free from its plate, its end risen, and the measure of that.
const ICON: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.04, 0.86), (0.96, 0.86)]),
    Stroke::Line(Plain, &[(0.92, 0.72), (0.6, 0.7), (0.32, 0.58), (0.1, 0.4)]),
    Stroke::Line(
        Plain,
        &[(0.92, 0.84), (0.6, 0.82), (0.36, 0.7), (0.18, 0.54)],
    ),
    Stroke::Arrow(Accent, (0.1, 0.8), (0.1, 0.5)),
];

const TEXT: &[(&str, &str, &str)] = &[
    (ID, "Test Strip", ""),
    (
        "prompt_ana_test_strip",
        "Type the size of the strip and how far its end rose, then click Find the strain",
        "",
    ),
    (
        "prompt_ana_test_strip_found",
        "OK puts the strain into the printing study",
        "",
    ),
    ("f_ana_strip_axis", "Strip lies along", ""),
    ("ana_strip_x", "x of the printer", ""),
    ("ana_strip_y", "y of the printer", ""),
    ("f_ana_strip_length", "Length", ""),
    ("f_ana_strip_width", "Width", ""),
    ("f_ana_strip_height", "Height above the legs", ""),
    (
        "f_ana_strip_legs",
        "Height of the legs (0: it lies flat)",
        "",
    ),
    ("f_ana_strip_leg", "Thickness of a leg", ""),
    ("f_ana_strip_gap", "Gap between two legs", ""),
    ("f_ana_strip_cut", "Cut free from one end on", ""),
    ("f_ana_strip_rose", "That end rose by", ""),
    ("f_ana_strip_two", "A second one along the other axis", ""),
    ("f_ana_strip_other", "Its end rose by", ""),
    ("f_ana_strip_find", "Find the strain", ""),
    ("f_ana_strip_found", "A layer shrinks by", ""),
    ("f_ana_strip_note", "How sure", ""),
    (
        "err_ana_strip_material",
        "The body of the printing study has no material with a stiffness",
        "",
    ),
    ("err_ana_strip_first", "Click Find the strain first", ""),
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: ID,
    summary: en("Finds how much a layer shrinks on your own printer, from a strip you printed, cut free and measured."),
    when: en("Before you rely on the warping of a Printing study: the strain differs from machine to machine, and with the settings of the beam or nozzle."),
    steps: &[
        en("Print a strip on thin legs, like a comb, one end of it solid down to the plate, in the material and with the settings of the part."),
        en("Cut the legs free with a thin saw or a wire, leave the solid end on the plate, and measure how far that end rose."),
        en("Add a Printing study, click Test Strip and type the sizes and the rise."),
        en("Click Find the strain, read how sure it is, and click OK."),
    ],
    inputs: &[
        en("Case: which printing study gets the strain; asked for only when there are several. Its material and whether it yields are taken from it."),
        en("Legs: a leg stands at the free end, then a gap and a leg in turns up to the solid end. The cubes of the computation are no larger than a leg and a gap."),
        en("Cut free from one end on: at least twice the height, and less than the whole length."),
        en("A second one along the other axis: of the same size, for a printer that shrinks differently along x and y. With one strip both are taken alike."),
    ],
    creates: en("The strains along x and y in the printing study; one undo step."),
    shortcuts: NONE,
    tips: en("Where the study asks for strains along and across the tracks, print the strips with all tracks along x of the printer: the strip along x then tells the one, the strip along y the other. A strip cannot tell the strain from the yield strength: the strain found belongs to the strength the material has here. Once all of the strip yields, a larger strain bends it no further, and the largest rise there can be is said. Flat on its plate a strip hardly bends, since every layer is held alike. Thin legs under a long strip take many cubes and time; 60 by 6 by 3 mm on legs of 1 mm is enough."),
    dev: dev("commands::test_strip::TestStrip -> kangal_additive::calibrate", &["crates/kangal-cmd-analysis/src/commands/test_strip.rs", "crates/kangal-additive/src/calibrate.rs"], "Study::kind (StudyKind::Form, PRINTING)"),
}];
