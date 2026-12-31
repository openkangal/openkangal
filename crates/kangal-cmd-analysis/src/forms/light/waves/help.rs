// SPDX-License-Identifier: AGPL-3.0-or-later
//! Help of Thin Layers, Light Guide and Grating Orders.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};

const ABOUT_LAYERS: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/light/thin.rs",
    "crates/kangal-cmd-analysis/src/forms/light/waves/layers.rs",
    "crates/kangal-optics/src/layers/mod.rs",
    "crates/kangal-optics/src/layers/plate.rs",
];
const ABOUT_GUIDE: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/light/guide.rs",
    "crates/kangal-cmd-analysis/src/forms/light/waves/guide.rs",
    "crates/kangal-optics/src/layers/fibre.rs",
    "crates/kangal-optics/src/layers/guide.rs",
    "crates/kangal-optics/src/layers/rod.rs",
];
const ABOUT_GRATING: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/light/grating.rs",
    "crates/kangal-cmd-analysis/src/forms/light/waves/grating.rs",
    "crates/kangal-optics/src/grooves/mod.rs",
];

pub(super) const LAYERS: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_light_layers",
        summary: en("Adds a case that says how much light a stack of thin layers throws back, lets through and keeps, for each colour and angle."),
        when: en("For coatings against reflections, layered mirrors, filters and metal films, before they go on a lens."),
        steps: &[
            en("Click Thin Layers, type the wavelength and the index of the body, and click OK."),
            en("Click Stack of Layers and type the layers, the one light meets first on top."),
            en("Click Compute, then look at the diagrams over the colours and over the angle."),
        ],
        inputs: &[
            en("Index and loss: n and k of the index n + ik; glass has no loss, metals much."),
            en("The body is endless, one face alone, or a plate whose two faces throw light to and fro; the second face is bare or has the same layers."),
            en("Diagram from, to: the wavelengths of the diagram."),
        ],
        creates: en("Thin Layers.n with its loads, solution and sensors; one undo step. No body is needed."),
        shortcuts: NONE,
        tips: en("A quarter of the wavelength is the wavelength over four times the index. The indices stay the same over the diagram: for a wide one compute at a few colours with the numbers of each."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, LIGHT_LAYERS); forms::light::waves::layers -> kangal_optics::layers", ABOUT_LAYERS, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_thin_layers",
        summary: en("Lists thin layers by index, loss and thickness."),
        when: en("In a Thin Layers study, and in a Light Guide study whose light runs in flat layers."),
        steps: &[en("Type a row for each layer, the first one light meets on top, and click OK.")],
        inputs: &[
            en("Layers: index, loss and thickness in nm, one row each; they can be pasted from a table."),
            en("Laid on one another so many times: the whole list again and again, as in a layered mirror."),
        ],
        creates: en("Stack of Layers.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Several stacks lie on one another in the order of the tree."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", ABOUT_LAYERS, "Study::loads (Load::Form), Item::rows"),
    },
];

pub(super) const GUIDE: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_light_guide",
    summary: en("Adds a case that finds the waves a round fibre or flat layers carry along, or follows light in a rod whose index falls outwards."),
    when: en("To see whether a fibre carries one wave alone, how much light goes from a laser or another fibre into it, and how long a rod lens must be."),
    steps: &[
        en("Click Light Guide, choose what guides the light, type its indices and sizes, and click OK."),
        en("For flat layers click Stack of Layers and type them."),
        en("Click Compute, then look at the waves and the diagrams."),
    ],
    inputs: &[
        en("Fibre: the indices of core and cladding, and the radius of the core; the cladding is taken as endless."),
        en("Radius of a laser beam: to where its light has fallen to 1/e² of the middle, in line with the fibre. What the end of the fibre throws back comes off besides."),
        en("Flat layers: the index above and below them; light is held only by a layer whose index is larger than both."),
        en("Rod: the index on its axis and how fast it falls; a ray is followed exactly."),
    ],
    creates: en("Light Guide.n with its solution and sensors; one undo step. No body is needed."),
    shortcuts: NONE,
    tips: en("Losses, bends of the fibre and strips that end at their sides are not counted. Weak waves (LP) stand for two or four exact ones and hold up to a step of the index of 0.02."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, LIGHT_GUIDE); forms::light::waves::guide -> kangal_optics::layers::{fibre, guide, rod}", ABOUT_GUIDE, "Analysis::studies (analysis::Study)"),
}];

pub(super) const GRATING: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_light_grating",
    summary: en("Adds a case that says how much light fine grooves send into each order, thrown back and through."),
    when: en("To choose depth and outline of a grating, or to see what grooves finer than the wavelength do. The way of the orders through a part is the matter of Bent Light Path."),
    steps: &[
        en("Click Grating Orders, type period, depth and outline, and click OK."),
        en("Click Compute, then look at the orders that carry light."),
    ],
    inputs: &[
        en("Outline: bars, saw teeth, teeth with two like sides, or a sine; slanted sides are cut into 16 steps."),
        en("Index and loss of the body: the grooves are cut into it; metals have a loss."),
        en("Order looked at: the numbers, the sensors and the diagram are of this one; above 0 it leans towards x."),
        en("Diagram over the colours: 41 more computations."),
    ],
    creates: en("Grating Orders.n with its solution and sensors; one undo step. No body is needed."),
    shortcuts: NONE,
    tips: en("The light comes square to the grooves. As many orders are reckoned with as it takes until the shares change by less than 0.1 %; metals may not get there, and the result says so. A sum of all light of 100 % does not show that the shares are right."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, LIGHT_GRATING); forms::light::waves::grating -> kangal_optics::grooves", ABOUT_GRATING, "Analysis::studies (analysis::Study)"),
}];
