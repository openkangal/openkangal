// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: chains of analyses in a design graph
//! (docs/design/design-loop.md, "Chains").

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[CHAIN, FILL, FROM_ANALYSIS, INTO_ANALYSIS];

const fn dev(code: &'static str, files: &'static [&'static str]) -> Dev {
    Dev {
        code,
        files,
        events: "run, select_row, ok, graph_edit",
        data: "design_loop::DesignLoop, analysis::Kind",
        kernel: "kangal_loop::Plan::chain",
        tests: &[
            "crates/kangal-commands/tests/analysis/session_study_chain_tests.rs::a_bracket_is_strong_stiff_and_lasting",
            "crates/kangal-loop/tests/chain.rs::a_chain_runs_in_order_and_hands_its_results_on",
        ],
        notes: &["docs/design/design-loop.md", "docs/design/field-exchange.md"],
    }
}

const CHAIN: ToolHelp = ToolHelp {
    id: "graph_chain",
    summary: en("Puts a chain of analyses into the graph: the studies of an analysis as wired blocks, or a template."),
    when: en("To let results go from one study into the next by themselves, for one design after the other."),
    steps: &[
        en("Choose the studies of an analysis, or a template, and click OK."),
        en("Of a template, give the open blocks what they stand for with Fill Inputs."),
        en("Lead more in: dimensions through Design Variable, a load or support through Condition Value."),
        en("To follow a course, such as a speed or a force over time, use Condition Over Time: the study is computed for each time, and what goes on from it follows."),
        en("Click Run. Only what is out of date is computed; the progress window names the study."),
    ],
    inputs: &[
        en("Every kind of study has a block. Its inputs are the settings of the kind, the results it can take, its material, conditions and table; one without a wire is as the study has it."),
        en("A whole result (temperatures, the pressure on walls, a loaded state) goes only into an input for the same; other wires are refused, with the reason."),
        en("Temperatures and wall pressure also go to a study of another analysis: between meshes, and between a part and the product it stands in."),
        en("A calculated bearing goes to all shaft bearings of a rotor that have none; several go one to each."),
    ],
    creates: en("Blocks and wires, one undo step. The studies themselves stay as they are."),
    shortcuts: NONE,
    tips: en("A graph with names on its blocks is a template of your own: open it, choose Analyses of the Graph, then Fill Inputs, and save it under another name."),
    dev: dev(
        "commands::chain::Chain, chain::whole::add, templates::Template::insert",
        &[
            "crates/kangal-cmd-graph/src/commands/chain.rs",
            "crates/kangal-cmd-graph/src/chain/ports.rs",
            "crates/kangal-cmd-graph/src/chain/perform.rs",
            "crates/kangal-cmd-graph/src/templates/mod.rs",
            "crates/kangal-cmd-analysis/src/design_bench/chain.rs",
        ],
    ),
};

const FILL: ToolHelp = ToolHelp {
    id: "graph_fill",
    summary: en("Lists what the blocks name in the documents, and what else each could name."),
    when: en("After a template was put in, or to use a graph for another part."),
    steps: &[
        en("Click an input; those without a mark are still open."),
        en("Click what it stands for in the second list. OK gives all of them to the blocks."),
    ],
    inputs: &[en(
        "Dimensions, studies and values of loads and supports of the analyses the graph names.",
    )],
    creates: en("Settings of the blocks, one undo step."),
    shortcuts: NONE,
    tips: en("Choose the study first: its loads and supports are listed with its name."),
    dev: dev(
        "commands::fill::Fill",
        &["crates/kangal-cmd-graph/src/commands/fill.rs"],
    ),
};

const FROM_ANALYSIS: ToolHelp = ToolHelp {
    id: "ana_chain",
    summary: en("Makes a design graph of this analysis and offers its studies as wired blocks."),
    when: en("When the Study Map is to run by itself: for other dimensions, with a goal, or with results of other analyses."),
    steps: &[en("Click it in the analysis; the new graph opens with Insert Chain, set to these studies. Click OK, then Run.")],
    inputs: &[],
    creates: en("A new design graph. The analysis stays as it is."),
    shortcuts: NONE,
    tips: en("What the chain computes stays in the graph; Compute in the analysis fills its own results."),
    dev: dev(
        "Workspace::run (ana_chain), commands::chain::Chain",
        &[
            "crates/kangal-core/src/workspace.rs",
            "crates/kangal-cmd-graph/src/commands/chain.rs",
        ],
    ),
};

const INTO_ANALYSIS: ToolHelp = ToolHelp {
    id: "graph_put",
    summary: en("Makes what the chain computed the solutions of the studies in the analyses."),
    when: en("To look at the results of a chain on the model, keep pictures of them or put them into a report."),
    steps: &[
        en("Give the model the design you want first, with Apply to Model."),
        en("Click Results into the Analysis. What was not computed for this design is computed now."),
    ],
    inputs: &[
        en("A study the chain computed as the analysis has it gets the result itself. One with other loads or settings becomes a new study with these."),
        en("A study loaded by the result of another analysis stays out: the analysis could not say what it was computed from."),
    ],
    creates: en("Solutions, and studies where the values differ: one undo step in each analysis. Undo in the graph takes them back too."),
    shortcuts: NONE,
    tips: en("The status bar names what was left out, and why."),
    dev: dev(
        "commands::put::IntoAnalysis, put::put, Workspace::put_chain_results",
        &[
            "crates/kangal-cmd-graph/src/put.rs",
            "crates/kangal-core/src/chain_results.rs",
            "crates/kangal-core/src/workspace_graph.rs",
        ],
    ),
};
