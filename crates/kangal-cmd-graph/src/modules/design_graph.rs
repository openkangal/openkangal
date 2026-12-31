// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `design_graph`: the workbench of design graphs
//! (docs/design/design-loop.md), their commands, blocks and texts.

use crate::commands::{
    apply::Apply, chain::Chain, clear::Clear, compare::Compare, documents::Documents,
    example::Example, fill::Fill, put::IntoAnalysis, run::Run,
};
use crate::registry::{Cmd, DesignGraphs, Factory, Group, Menu, Place, Registrar};
use crate::workbench::WorkbenchId::{Analysis as ANA, DesignGraph as GRAPH};
use kangal_loop::How;

const TAB: &str = "tab_design_graph";
const RUN: &str = "tb_graph_run";
const DESIGNS: &str = "tb_graph_designs";

pub fn register(r: &mut Registrar) {
    r.workbench(GRAPH, "wb_design_graph", None, 60);
    r.design_graphs(DesignGraphs {
        blocks: crate::blocks::add,
        report: crate::report::report,
        choices: crate::choices::choices,
    });
    // Makes a document: the workspace runs it (workspace_graph.rs).
    r.command(Cmd::new("new_design_graph").without_document());
    r.menu(Menu::File, 18, "new_design_graph");
    r.item("tb_no_document", 18, "new_design_graph");
    let made: [(&'static str, Factory); 10] = [
        ("graph_documents", |_| Box::new(Documents::default())),
        ("graph_run", |_| Box::new(Run(How::All))),
        ("graph_run_once", |_| Box::new(Run(How::Once))),
        ("graph_example", |_| Box::new(Example)),
        ("graph_chain", |_| Box::new(Chain::default())),
        ("graph_fill", |_| Box::new(Fill::default())),
        ("graph_compare", |_| Box::new(Compare::default())),
        ("graph_clear", |_| Box::new(Clear)),
        ("graph_apply", |_| Box::new(Apply::default())),
        ("graph_put", |_| Box::new(IntoAnalysis)),
    ];
    for (id, make) in made {
        r.command(Cmd::new(id).on(GRAPH).create(make));
    }
    type Ids = &'static [&'static str];
    let groups: [(&'static str, Ids, Ids); 2] = [
        (
            RUN,
            &["graph_run", "graph_documents"],
            &[
                "graph_run_once",
                "graph_chain",
                "graph_fill",
                "graph_example",
            ],
        ),
        (
            DESIGNS,
            &["graph_compare", "graph_apply"],
            &["graph_put", "graph_clear"],
        ),
    ];
    for (i, (name, large, small)) in groups.into_iter().enumerate() {
        r.group(Group {
            name,
            place: Place::Ribbon(GRAPH, TAB),
            order: 10 * (i as u32 + 1),
            large,
            small,
        });
        for (k, id) in large.iter().chain(small).enumerate() {
            r.item(name, 10 * (k as u32 + 1), id);
        }
    }
    // From an analysis: the workspace makes the graph and opens Insert Chain.
    r.command(Cmd::new("ana_chain").on(ANA));
    r.item("tb_ana_cases", 6, "ana_chain");
    r.help(crate::help::design_graph::ENTRIES);
    r.help(crate::help::chain::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; English only for now.
const TEXT: &[(&str, &str, &str)] = &[
    ("wb_design_graph", "Design Graph", ""),
    ("tab_design_graph", "DESIGN GRAPH", ""),
    ("start_new_design_graph", "New design graph", ""),
    ("new_design_graph", "New Design Graph", ""),
    ("tb_graph_run", "RUN", ""),
    ("tb_graph_designs", "DESIGNS", ""),
    ("graph_documents", "Analyses of the Graph", ""),
    (
        "prompt_graph_documents",
        "Click the analyses the blocks may use",
        "",
    ),
    ("f_graph_documents", "Open analyses", ""),
    ("graph_no_analysis", "Open or make an analysis first", ""),
    ("graph_run", "Run", ""),
    ("graph_run_once", "Run Once", ""),
    ("graph_chain", "Insert Chain", ""),
    (
        "prompt_graph_chain",
        "Choose the blocks to put into the graph",
        "",
    ),
    ("f_graph_chains", "Chains", ""),
    ("f_graph_chain_about", "What it does", ""),
    ("graph_chain_of", "Studies of {}", ""),
    (
        "graph_chain_of_about",
        "Every study of this analysis as a block, wired as the Study Map links them.",
        "",
    ),
    (
        "graph_template_part",
        "Template: strong, stiff, lasting and light",
        "",
    ),
    (
        "graph_template_part_about",
        "A part under loads: its strength, first frequency and life, and the dimension that makes \
         it lightest while all three hold.",
        "",
    ),
    ("graph_template_pump", "Template: pump wheel and its flow", ""),
    (
        "graph_template_pump_about",
        "Sizes a pump wheel for a flow and a head, makes the design with its measures, computes \
         the flow through it, and loads the part with the pressure.",
        "",
    ),
    ("graph_template_engine", "Template: small turbojet", ""),
    (
        "graph_template_engine_about",
        "Sizes compressor, combustor, turbine and nozzle one after the other. Turns both wheels and \
         heats the hot one: strength, bursting, vibration, creep and life, the life of the \
         bearings, and the critical speed of the shaft on them.",
        "",
    ),
    ("graph_fill", "Fill Inputs", ""),
    (
        "prompt_graph_fill",
        "Click an input, then what it stands for",
        "",
    ),
    ("f_graph_inputs", "Inputs", ""),
    ("f_graph_input_choices", "Can be", ""),
    ("graph_input_open", "not chosen", ""),
    ("graph_no_inputs", "No block names anything in a document", ""),
    (
        "graph_no_choices",
        "Nothing of the open analyses fits here: choose others with Analyses of the Graph",
        "",
    ),
    ("ana_chain", "Studies as a Graph", ""),
    ("graph_example", "Example: Thickness for a Stress Limit", ""),
    (
        "prompt_graph_example",
        "Choose the dimension on Design Variable",
        "",
    ),
    ("prompt_graph_run", "Computing the designs", ""),
    ("graph_design_n", "Design {}", ""),
    ("graph_works", "{}, {} of {}: {}", ""),
    ("graph_compare", "Compare Designs", ""),
    (
        "prompt_graph_compare",
        "Click a design to see it on the graph",
        "",
    ),
    ("f_graph_ended", "Rounds", ""),
    ("f_graph_table", "Designs", ""),
    ("f_graph_why", "Notes", ""),
    ("f_graph_slopes", "Changes", ""),
    ("graph_not_followed", "{} is not followed: {}", ""),
    (
        "graph_slopes_used",
        "{}: the changes told the right way {} of {} times. The search goes by them.",
        "",
    ),
    (
        "graph_slopes_misled",
        "{}: the changes told the right way only {} of {} times. The search goes by the results alone.",
        "",
    ),
    (
        "graph_slopes_none",
        "{}: no changes known. The search goes by the results alone.",
        "",
    ),
    ("f_graph_give", "Give this design to the model", ""),
    ("f_graph_show", "Show", ""),
    ("f_graph_along", "Over", ""),
    ("f_graph_chart", "Chart", ""),
    ("graph_col_design", "Design", ""),
    ("graph_at_most", "At most {}", ""),
    ("graph_at_least", "At least {}", ""),
    ("graph_showing", "Shown: design {} of {}", ""),
    ("graph_showing_best", "Shown: the best, design {} of {}", ""),
    (
        "graph_showing_nearest",
        "Shown: the nearest to the limits, design {} of {}",
        "",
    ),
    ("graph_as_drawn", "{}, the part as drawn", ""),
    (
        "graph_least_designs",
        "At least {}: {} to change, and 2 more",
        "",
    ),
    ("graph_design_finer", "The best design on a finer mesh", ""),
    ("graph_design_head", "Design and studies", ""),
    (
        "graph_design_tip",
        "Every variable that leads in here changes the design; all results that lead out are computed from it.",
        "",
    ),
    ("graph_many", "{} values", ""),
    ("graph_first_of", "(first of {})", ""),
    ("graph_kept", "Holds", ""),
    ("graph_kept_within", "Missed, but within {} %", ""),
    ("graph_broken", "Does not hold", ""),
    ("graph_none", "-", ""),
    ("graph_not_computed", "Not computed", ""),
    ("graph_clear", "Clear Rounds", ""),
    ("prompt_graph_clear", "Clearing the rounds", ""),
    (
        "note_graph_cleared",
        "{} designs cleared; Undo brings them back",
        "",
    ),
    ("graph_put", "Results into the Analysis", ""),
    (
        "prompt_graph_put",
        "Putting the results of the chain into its analyses",
        "",
    ),
    ("note_graph_put", "{}", ""),
    ("graph_put_into", "With results now: {}", ""),
    (
        "graph_put_brought",
        "left out, the result of another analysis loads it",
        "",
    ),
    (
        "graph_put_other",
        "left out, the design or the analysis is another one now",
        "",
    ),
    (
        "graph_put_before",
        "left out, because a study it goes on from is",
        "",
    ),
    ("err_graph_put_none", "The graph has no study to compute", ""),
    ("err_graph_put_closed", "The analysis is not open", ""),
    (
        "err_graph_put_read_only",
        "The analysis is open for reading only",
        "",
    ),
    (
        "err_graph_put_changed",
        "The analysis has changed: run the command again",
        "",
    ),
    ("graph_apply", "Apply to Model", ""),
    ("prompt_graph_apply", "OK changes these dimensions", ""),
    ("f_graph_design", "Design", ""),
    ("f_graph_changes", "Changes", ""),
    ("f_graph_note", "Note", ""),
    ("note_graph_ended", "{}", ""),
    ("note_graph_refused", "The graph cannot run: {}", ""),
    (
        "note_graph_given",
        "The model has the values of design {}",
        "",
    ),
    ("graph_not_open", "the analysis {} is not open", ""),
    ("graph_end_once", "The graph ran once.", ""),
    (
        "graph_end_holds",
        "All requirements hold after {} designs.",
        "",
    ),
    (
        "graph_end_holds_within",
        "All requirements are kept after {} designs, but one or more only within the tolerance.",
        "",
    ),
    (
        "graph_end_not_computed",
        "{} could not be computed: Compare Designs says why.",
        "",
    ),
    ("graph_end_open", "Run tries {} of them again.", ""),
    (
        "graph_end_settled",
        "The values settled after {} designs.",
        "",
    ),
    (
        "graph_end_settled_broken",
        "The values settled after {} designs, but a requirement does not hold.",
        "",
    ),
    (
        "graph_end_circles",
        "Stopped after {} designs: the same values come again and again.",
        "",
    ),
    (
        "graph_end_found",
        "Found the best design after {} designs.",
        "",
    ),
    (
        "graph_end_found_most",
        "The best of {} designs, the most allowed.",
        "",
    ),
    (
        "graph_end_found_coarse",
        "The best of {} designs on this mesh.",
        "",
    ),
    (
        "graph_finer_holds",
        "On a finer mesh it keeps all limits too.",
        "",
    ),
    (
        "graph_finer_within",
        "On a finer mesh it keeps one or more limits only within the tolerance.",
        "",
    ),
    (
        "graph_finer_broken",
        "On a finer mesh it breaks a limit: make the mesh finer and run again.",
        "",
    ),
    (
        "graph_finer_moved",
        "The largest change there is {} % ({}).",
        "",
    ),
    (
        "graph_finer_not",
        "On a finer mesh it could not be computed: {}.",
        "",
    ),
    ("graph_on_finer", "{}: {}, on a finer mesh {}", ""),
    (
        "graph_end_not_found",
        "None of {} designs keeps all limits; the nearest is marked.",
        "",
    ),
    (
        "graph_end_most",
        "Stopped after {} designs, the most allowed.",
        "",
    ),
    ("graph_end_failed", "Stopped at design {}.", ""),
    (
        "graph_end_stopped",
        "Stopped by the user after {} designs.",
        "",
    ),
    ("graph_title", "Design graph {}", ""),
    ("graph_choose", "Choose...", ""),
    ("graph_not_there", "not in the open documents", ""),
    ("graph_search", "search", ""),
    (
        "graph_offer_back",
        "This wire closes a circle. It can carry the value of the round before.",
        "",
    ),
    ("graph_offer_start", "In the first round", ""),
    ("graph_offer_make", "Feedback Wire", ""),
    ("graph_from_before", "from the round before", ""),
    (
        "graph_start",
        "Double-click to add a block. Begin with Design Variable and Study Result.",
        "",
    ),
    ("err_graph_only", "Only in a design graph", ""),
    ("err_graph_refused", "The graph cannot run", ""),
    (
        "err_graph_no_design",
        "Run the graph first: there is no such design",
        "",
    ),
    (
        "err_graph_changed",
        "The blocks changed since this design: run the graph again",
        "",
    ),
];
