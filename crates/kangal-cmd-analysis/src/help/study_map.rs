// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Study Map (docs/design/study-map.md).

use super::analysis::dev;
use super::{en, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-core/src/study_map/mod.rs",
    "crates/kangal-model/src/analysis/join.rs",
    "crates/kangal-model/src/analysis/open.rs",
    "crates/kangal-app/src/study_map/mod.rs",
    "crates/kangal-app/src/study_map/source.rs",
    "crates/kangal-app/src/node_canvas/route/mod.rs",
];

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "ana_map",
    summary: en("Shows all studies of the analysis as cards, with what each still needs and what goes from one into another."),
    when: en("To choose the kind of analysis, to lead results of one study into the next, and to see how far everything is. An analysis opens with it."),
    steps: &[
        en("Double-click a kind of study at the left, or drag it onto the map; the menu of the workbenches at the upper left lists the same kinds under Analysis. Dropped on a card, the new study goes on from the results of that one."),
        en("Drag what it is computed on, the part, a material, a mesh or all of it, from the top of the list onto the map, and lead wires from its dots to the study. Dropped on a study, it is connected at once."),
        en("Click a row of a card to do that step; a red row says what is missing."),
        en("Drag from the Results row of one card to another card to lead its results there; drag from it again, or off the wire, to lead them to one more study."),
        en("Click Compute on a card: what goes into it is computed first."),
        en("Double-click a card, or click Open, for the 3D view and the tree of that study."),
    ],
    inputs: &[],
    creates: en("Studies and the links between them; each edit is one undo step."),
    shortcuts: NONE,
    tips: en("Nothing is connected by itself: a red ring at a row is an input the study cannot be computed without; click it for a list of what could go there. Strong wires carry results, thin wires what studies are computed on. One dot leads to any number of studies. Right-click a wire to cut it, which leaves the input open, or to give the study its own copy of the mesh or material; where several wires run as one, the menu names each branch. A wire that has to run back goes round the cards, with an arrow on its way; Arrange puts what gives left of what takes. Home shows all cards, Delete takes out the chosen card or wire."),
    dev: dev("Session::study_map, Session::map_edit (study_map::MapEdit), Session::open_study", FILES, "Study::place, Study::open, Analysis::sources"),
}];
