// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entries of the ARTISAN tab: its own commands, and an entry
//! for each block made from its node type.

use super::{en, Dev, Text, ToolHelp, NONE};
use kangal_core::artisan::engine::NodeDef;

const DEV: Dev = Dev {
    code: "artisan_workbench (Session::run_artisan, place_block, artisan_parameter_blocks, artisan_source_fragment); artisan_blocks::AREAS; artisan_dimension (DIMENSION, writes, refusal)",
    files: &[
        "crates/kangal-model/src/artisan_blocks.rs",
        "crates/kangal-core/src/artisan_workbench.rs",
        "crates/kangal-model/src/artisan_dimension.rs",
        "crates/kangal-cmd-texture/src/modules/artisan_blocks.rs",
        "crates/kangal-app/src/artisan_canvas/mod.rs",
    ],
    events: "run(<id>); artisan_edit, take_graph_left, take_graph_fit",
    data: "FeatureKind::Artisan (its graph)",
    kernel: "",
    tests: &[],
    notes: &["docs/design/artisan-core.md"],
};

const PLACE: Text = en("Click the icon: the block comes to the middle of the canvas, in the open graph (a new graph is made when the part has none). Drag its ports to wire it; its settings are in the inspector. Double-click on empty canvas finds any block by name.");

const ANGLES: Text = en("The wires of the graph of a part carry angles in radians; a port that takes one says so with rad behind its name. Type 90 deg, or 90 with the degree sign, for an angle in degrees: the block To radians does the same for a wire.");

/// The entry of the block of node type `def`.
pub fn block_help(id: &'static str, def: &NodeDef) -> ToolHelp {
    let ports = def.inputs.iter().map(|p| (p.name, p.summary));
    let options = def.options.iter().map(|o| (o.name, o.summary));
    let inputs: Vec<Text> = ports
        .chain(options)
        .map(|(name, summary)| en(format!("{name}: {summary}").leak()))
        .collect();
    let outputs: Vec<String> = def
        .outputs
        .iter()
        .map(|p| format!("{}: {}", p.name, p.summary))
        .collect();
    ToolHelp {
        id,
        summary: en(def.summary),
        when: NONE,
        steps: &[PLACE],
        inputs: inputs.leak(),
        creates: en(outputs.join(" ").leak()),
        shortcuts: NONE,
        tips: match def.inputs.iter().any(|p| p.angle().is_some()) {
            true => ANGLES,
            false => NONE,
        },
        dev: DEV,
    }
}

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "artisan_parameters",
        summary: en("Puts every parameter of the part into the graph as a block: a column for each feature, in a group with its name."),
        when: en("When a graph is to read or drive the dimensions a part already has."),
        steps: &[
            en("Run it with a graph open (or none: a new one is made). Each block shows the parameter's value."),
            en("Wire a block's output to read the parameter. Wire a number into its input, or type one there, and the graph drives the parameter: the pad, hole or pattern follows."),
        ],
        inputs: &[],
        creates: en("Dimension blocks in the open graph, in one Undo step."),
        shortcuts: NONE,
        tips: en("One feature only: Dimensions to Graph in its tree menu, or drag it onto the canvas with Shift. A parameter a formula or another graph drives cannot be driven too, and a graph cannot drive what it reads through the same wires: the refusal says what depends on it. What a graph publishes gets no block."),
        dev: DEV,
    },
    ToolHelp {
        id: "artisan_insert_file",
        summary: en("Puts blocks saved in a file into the graph, a cluster above all."),
        when: en("When a way of working made in one part is wanted in another."),
        steps: &[
            en("In the first graph select the blocks, or the cluster, right-click one and take Save to File."),
            en("In the other graph run Blocks from File and choose the file. The blocks land where the canvas looks, wired among themselves as they were."),
        ],
        inputs: &[],
        creates: en("The blocks of the file in the open graph (a new one if there is none), in one Undo step."),
        shortcuts: NONE,
        tips: en("The file is a copy: a change to it later does not reach the graphs that took it. Blocks that read this part's geometry or dimensions look for the same names in the other part."),
        dev: DEV,
    },
    ToolHelp {
        id: "artisan_leave",
        summary: en("Closes the canvas and goes back to the workbench used before Artisan."),
        when: NONE,
        steps: &[en("Click it when the graph is done. The graph stays in the part as Artisan.N; double-click it in the tree, or choose Edit Graph, to open it again.")],
        inputs: &[],
        creates: NONE,
        shortcuts: NONE,
        tips: en("What was changed while the canvas was open is one Undo step."),
        dev: DEV,
    },
    ToolHelp {
        id: "fit_graph",
        summary: en("Shows every block of the open graph in the canvas."),
        when: en("When blocks lie outside the canvas, or after blocks were added from elsewhere."),
        steps: &[en("Click it. The Fit button in the head of the canvas and the Home key do the same. Once more, and a large graph is shown from its beginning, large enough to read.")],
        inputs: &[],
        creates: NONE,
        shortcuts: NONE,
        tips: en("It works for the graph of a part and for a design graph, and is greyed out while neither is open."),
        dev: DEV,
    },
];
