// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: design graphs (docs/design/design-loop.md).

use super::{en, Dev, Text, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[NEW, DOCUMENTS, RUN, ONCE, EXAMPLE, COMPARE, APPLY, CLEAR];

const NOTES: &[&str] = &["docs/design/design-loop.md", "docs/format/kgraph.md"];
const TESTS: &[&str] = &[
    "crates/kangal-commands/tests/analysis/session_design_graph_tests.rs::a_thickness_is_found_for_stress_and_mass",
];

const fn dev(code: &'static str, files: &'static [&'static str]) -> Dev {
    Dev {
        code,
        files,
        events: "run, graph_edit, select_row, set_field, press, ok",
        data: "design_loop::DesignLoop (kangal_loop::DesignGraph, History)",
        kernel: "kangal_analysis::compute",
        tests: TESTS,
        notes: NOTES,
    }
}

const FREE: Text =
    en("The model never changes while a graph runs: designs are computed in copies.");

const NEW: ToolHelp = ToolHelp {
    id: "new_design_graph",
    summary: en("A graph of blocks that changes a design, analyses it, and goes on from what came out."),
    when: en("To let the program find a thickness, a radius or a count that keeps limits of stress, mass or frequency."),
    steps: &[
        en("Make the part and its analysis, then click New Design Graph in it: the graph names that analysis."),
        en("Add Design Variable and choose a dimension; add Study Result and choose a study and a number of it."),
        en("Add Requirement for each limit, and wire the results into it."),
        en("Either wire a rule back to the variable (the wire is offered as a feedback wire) and add Repeat, or add Goal Search and give the variables a range, or a list of the only values they may have."),
        en("For things one can buy add Catalogue (a table of items) or Design Choice (a list of sizes), wire what they give into the variables, and turn on their setting search: Goal Search then tries only what is on the list."),
        en("Click Run."),
    ],
    inputs: &[
        en("Part Value: what a cost (Part Cost in Manufacturing) or a formula of the part gives for the design; for a limit, or as what Goal Search makes least."),
        en("Lengths are in mm, angles in degrees, stresses in MPa, masses in kg on the wires."),
        en("Feedback wire: carries the value of the round before. It has a start value for the first round."),
    ],
    creates: en("A document of its own beside the part and the analysis, saved as .kgraph with the designs it computed."),
    shortcuts: NONE,
    tips: FREE,
    dev: dev(
        "Workspace::new_design_graph, Session::graph_edit",
        &[
            "crates/kangal-loop/src/lib.rs",
            "crates/kangal-model/src/design_loop/mod.rs",
            "crates/kangal-core/src/workspace_graph.rs",
            "crates/kangal-core/src/session_graph.rs",
            "crates/kangal-cmd-graph/src/blocks.rs",
        ],
    ),
};

const DOCUMENTS: ToolHelp = ToolHelp {
    id: "graph_documents",
    summary: en("Chooses the analyses whose studies and designs the blocks may use."),
    when: en("When a graph is to use more than the analysis it was made in."),
    steps: &[en(
        "Click an analysis to mark it or take the mark off, then OK.",
    )],
    inputs: &[en(
        "Open analyses: all that are open, and those the graph names already.",
    )],
    creates: en(
        "Links to the analyses in the graph. The analyses and the parts know nothing of it.",
    ),
    shortcuts: NONE,
    tips: en("The graph looks for its analyses beside its own file when it is opened."),
    dev: dev(
        "commands::documents::Documents",
        &["crates/kangal-cmd-graph/src/commands/documents.rs"],
    ),
};

const RUN: ToolHelp = ToolHelp {
    id: "graph_run",
    summary: en("Computes design after design until the requirements hold, the values settle, the best is found, or the most rounds are reached."),
    when: en("When the blocks are wired. Again after a stop, to go on, and after a change."),
    steps: &[
        en("Click Run. The progress window names the design being computed; Cancel keeps the finished ones."),
        en("The status bar says how the rounds ended. Compare Designs shows all of them."),
        en("With Goal Search: a design that could not be computed is no bad design. The next Run tries it once more; one that a limit of time or memory ended, every time."),
    ],
    inputs: &[
        en("Most rounds, and when values count as settled: settings of the block Repeat."),
        en("Most designs: a setting of the block Goal Search. It needs two more than there are values to change; the block says how many that is."),
        en("Slopes: a setting of the block Goal Search. It then also computes how the largest stress, the largest displacement, the mass, the highest temperature or the frequency of a study with one mode changes with each dimension. Each of these but the mass takes about as long as the study again, and with several dimensions far fewer designs are needed. Where the changes mislead, the search goes by the results alone."),
        en("Follow: a setting of Goal Search, on for a new one. All designs get the mesh of the design as it is, moved to their shape, so that they differ by their shape and not by their meshes. One whose elements would get too poor is meshed anew."),
        en("Finer: a setting of Goal Search. The best design is computed once more on a finer mesh, and the status bar says whether it still keeps all limits. It stays the best either way."),
    ],
    creates: en("The rounds, kept in the graph as one undo step. A design computed once is not computed again."),
    shortcuts: NONE,
    tips: FREE,
    dev: dev(
        "commands::run::Run, run::run, documents::Documents",
        &[
            "crates/kangal-cmd-graph/src/run.rs",
            "crates/kangal-cmd-graph/src/documents.rs",
            "crates/kangal-cmd-analysis/src/design_bench.rs",
        ],
    ),
};

const ONCE: ToolHelp = ToolHelp {
    id: "graph_run_once",
    summary: en("Computes one more design."),
    when: en("To work by hand: type a value into a Design Variable, run once, look, change it."),
    steps: &[en("Change a value on a block, then click Run Once.")],
    inputs: &[],
    creates: en("One round more, kept beside the others for Compare Designs."),
    shortcuts: NONE,
    tips: FREE,
    dev: dev(
        "commands::run::Run",
        &["crates/kangal-cmd-graph/src/commands/run.rs"],
    ),
};

const EXAMPLE: ToolHelp = ToolHelp {
    id: "graph_example",
    summary: en("Puts the blocks of a whole design loop into the graph: a thickness that just keeps a stress limit."),
    when: en("As a beginning, to change into your own loop."),
    steps: &[
        en("Click the example, then the block Design Variable, and choose the thickness as its dimension."),
        en("Type your limit into the Requirement, then click Run."),
    ],
    inputs: &[en("The first study with a stress is chosen already; Study Result takes another one.")],
    creates: en("Seven blocks and a feedback wire: thickness times the root of stress over limit is the next thickness, as bending has it, until the limit is kept and at least 90 % of it is used."),
    shortcuts: NONE,
    tips: en("Other shapes follow another rule; Goal Search needs none."),
    dev: dev(
        "commands::example::Example",
        &["crates/kangal-cmd-graph/src/commands/example.rs"],
    ),
};

const COMPARE: ToolHelp = ToolHelp {
    id: "graph_compare",
    summary: en("The designs side by side, as a table and a chart."),
    when: en("After Run, to see how the results follow the dimensions, and to choose a design."),
    steps: &[
        en("Click a row: the wires of the graph show the values of that design."),
        en("Choose what the chart shows, and over what."),
        en("Give this design to the model changes the dimensions of the design."),
    ],
    inputs: &[
        en("Designs: a column for each variable, result and requirement. A star marks the best that Goal Search found."),
        en("Notes: what went wrong in the chosen design, and what the results of the best one are on a finer mesh."),
        en("Changes: with the setting Slopes, how each goal and limit changes for one more unit of each dimension at the chosen design, and how often that told the way to the next one."),
        en("Missed, but within a percentage: beyond the limit, and kept only by the tolerance of the Requirement."),
    ],
    creates: en("Nothing, unless a design is given to the model: that is one undo step."),
    shortcuts: NONE,
    tips: en("The table can be saved for a spreadsheet."),
    dev: dev(
        "commands::compare::Compare, designs::Setting",
        &[
            "crates/kangal-cmd-graph/src/commands/compare.rs",
            "crates/kangal-cmd-graph/src/designs.rs",
        ],
    ),
};

const CLEAR: ToolHelp = ToolHelp {
    id: "graph_clear",
    summary: en("Forgets the rounds and the designs that were computed."),
    when: en("To begin anew, or to make the file of the graph smaller."),
    steps: &[en("Click Clear Rounds. Undo brings them back.")],
    inputs: &[],
    creates: en("An empty history. Blocks, wires and the model stay; the next Run computes every design again."),
    shortcuts: NONE,
    tips: en("A change of the blocks needs no clearing: Run begins anew by itself where it must."),
    dev: dev(
        "commands::clear::Clear",
        &["crates/kangal-cmd-graph/src/commands/clear.rs"],
    ),
};

const APPLY: ToolHelp = ToolHelp {
    id: "graph_apply",
    summary: en("Gives the dimensions of a computed design to the model."),
    when: en("When a design is found that you want to keep."),
    steps: &[
        en("Click Apply to Model. It begins with the design shown on the graph, else the best, else the last."),
        en("Look at the changes, then OK."),
    ],
    inputs: &[
        en("Design: its number in Compare Designs."),
        en("Changes: each dimension as it is and as it will be."),
    ],
    creates: en("Changed dimensions, one undo step: Undo in the graph or in the part takes it back."),
    shortcuts: NONE,
    tips: en("The rounds of the graph still hold afterwards."),
    dev: dev(
        "commands::apply::Apply, give::give, Workspace::apply_design_changes",
        &[
            "crates/kangal-cmd-graph/src/commands/apply.rs",
            "crates/kangal-cmd-graph/src/give.rs",
            "crates/kangal-core/src/workspace_design_trial.rs",
        ],
    ),
};
