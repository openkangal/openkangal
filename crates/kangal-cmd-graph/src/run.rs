// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs the rounds of the open design graph (docs/design/design-loop.md,
//! "Running"): a long operation. The designs are computed in copies; what
//! came out is kept in the graph as one undo step.

use crate::chain_results::ChainResults;
use crate::command::Cx;
use crate::design_loop::DesignLoop;
use crate::documents::Documents;
use crate::i18n::tr;
use crate::progress;
use crate::registry::registry;
use crate::words;
use kangal_artisan::{CancelToken, GraphError, NodeId};
use kangal_loop::{DesignGraph, End, History, How, Step, SEARCH, VARIABLE};
use std::sync::Arc;

/// Runs the graph; the error says in words why it cannot run.
pub fn run(cx: &mut Cx, how: How) -> Result<End, String> {
    let only = || tr(cx.options.language, "err_graph_only").to_owned();
    let mut own = cx.doc.design_loop().ok_or_else(only)?.clone();
    let end = rounds(cx, &mut own, how)?;
    if cx.doc.design_loop() != Some(&own) {
        cx.doc.checkpoint();
        if let Some(kept) = cx.doc.design_loop_mut() {
            *kept = own;
        }
    }
    // The design just made by hand; after rounds the one that matters: the
    // best, else the last.
    let last = cx.doc.design_loop().map_or(0, |g| g.history.rounds.len());
    cx.graph.shown = last.checked_sub(1).filter(|_| how == How::Once);
    Ok(end)
}

/// Computes the chain of the graph for the design as it is, whatever its
/// blocks would give the variables, and leaves the graph alone. Returns the
/// keys of its tasks; their studies are in `cx.graph.chains`.
pub(crate) fn as_it_is(cx: &mut Cx) -> Result<Vec<u64>, String> {
    let only = || tr(cx.options.language, "err_graph_only").to_owned();
    let mut own = cx.doc.design_loop().ok_or_else(only)?.clone();
    without_values(&mut own.graph).map_err(|e| e.0)?;
    own.history = History::default();
    let before = cx.graph.runner.clone();
    let end = rounds(cx, &mut own, How::Once);
    let chain = std::mem::replace(&mut cx.graph.runner, before).chain;
    match end? {
        End::Stopped => Err(tr(cx.options.language, "err_ana_stopped").to_owned()),
        _ => Ok(chain),
    }
}

/// Nothing gives a variable of `graph` a value: each has that of the model.
fn without_values(graph: &mut DesignGraph) -> Result<(), GraphError> {
    let of = |g: &DesignGraph, ty: &str| -> Vec<NodeId> {
        let own = g.graph().nodes.iter().filter(|n| n.ty == ty);
        own.map(|n| n.id).collect()
    };
    for search in of(graph, SEARCH) {
        graph.remove_node(search)?;
    }
    let variables = of(graph, VARIABLE);
    graph.feedback.retain(|f| !variables.contains(&f.to.node));
    let own = &mut graph.blocks.graph;
    own.wires.retain(|w| !variables.contains(&w.to.node));
    for id in variables {
        if let Some(n) = own.node_mut(id) {
            n.constants.clear();
        }
    }
    Ok(())
}

/// Runs rounds of `own`, a copy of the graph of the document.
fn rounds(cx: &mut Cx, own: &mut DesignLoop, how: How) -> Result<End, String> {
    let lang = cx.options.language;
    if let Some(link) = cx.graph.not_open(cx.doc.shown_links()) {
        return Err(tr(lang, "graph_not_open").replacen("{}", &link.name, 1));
    }
    let mut runner = std::mem::take(&mut cx.graph.runner);
    let cancel = CancelToken::new();
    let graph = own.clone();
    let sources = &cx.graph;
    let mut count = 0;
    let mut watch = |step: Step| {
        let (index, line) = match step {
            Step::Begins { number, .. } => {
                count = number;
                (number - 1, words::design(lang, number))
            }
            Step::Works {
                number,
                block,
                at,
                of,
            } => {
                let block = words::block_name(&graph, block, sources);
                (number - 1, words::works(lang, number, [at, of], &block))
            }
            Step::Finer => (count, tr(lang, "graph_design_finer").to_owned()),
            Step::Finished(_) => return,
        };
        if !progress::feature(index, &line) {
            cancel.cancel();
        }
    };
    // The rounds end when the best design is found: the most there may be is
    // no total.
    progress::begin_work(&cx.doc.state.name, "progress_study", None);
    let mut world = Documents::of(own, &cx.graph, &cx.options, &cx.library);
    let end = runner.run(
        &own.graph,
        registry().graph_blocks(),
        &mut world,
        &mut own.history,
        how,
        &mut watch,
        &cancel,
    );
    let solved: Vec<_> = world.results().map(Arc::new).collect();
    own.same = world.same;
    cx.graph.chains.extend(solved);
    let is_of = |c: &Arc<ChainResults>| c.tasks.iter().any(|t| runner.chain.contains(&t.0));
    cx.graph.chains.retain(is_of);
    cx.graph.runner = runner;
    if end == Ok(End::Stopped) {
        progress::stopped_inside();
    }
    end.map_err(|e| words::with_names(&e.0, own, &cx.graph))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_artisan::Value;

    #[test]
    fn a_design_as_it_is_has_no_values_of_the_graph() {
        let mut g = DesignGraph::default();
        let blocks = kangal_loop::Blocks::standard();
        let [variable, search, number] = [VARIABLE, SEARCH, kangal_loop::ROUND]
            .map(|ty| g.blocks.graph.add_node(blocks.registry(), ty).unwrap());
        let put = g.blocks.graph.node_mut(variable).unwrap();
        put.constants
            .insert("value".into(), vec![Value::Number(3.0)]);
        without_values(&mut g).unwrap();
        let left: Vec<NodeId> = g.graph().nodes.iter().map(|n| n.id).collect();
        assert_eq!(left, [variable, number]);
        assert!(!left.contains(&search));
        assert!(g.graph().node(variable).unwrap().constants.is_empty());
    }
}
