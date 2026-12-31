// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stays the same over the rounds of a run.

use crate::blocks::{Blocks, Role};
use crate::graph::DesignGraph;
use crate::order::circle;
use crate::stamps::dimension;
use crate::world::{Ask, World};
use kangal_artisan::{GraphError, Node, NodeId, Value};
use std::collections::BTreeMap;

/// What stays the same over the rounds of a run.
pub(crate) struct Plan<'a> {
    pub graph: &'a DesignGraph,
    pub blocks: &'a Blocks,
    pub variables: Vec<NodeId>,
    pub asks: Vec<(NodeId, Ask)>,
    /// Each after those that lead to it.
    pub tasks: Vec<NodeId>,
    pub repeat: Option<NodeId>,
    pub search: Option<NodeId>,
    /// The values of the model, for variables without one of their own.
    pub now: BTreeMap<NodeId, f64>,
}

/// What goes into a round.
#[derive(Clone, Debug, Default)]
pub(crate) struct Given {
    /// What the feedback wires carry, in their order.
    pub fed: Vec<Vec<Value>>,
    /// The values a search tries, for variables without one of their own.
    pub tried: BTreeMap<NodeId, f64>,
    /// The names it tries, for blocks that choose.
    pub items: BTreeMap<NodeId, String>,
}

/// The most rounds and the most designs of a search that can be asked for: each
/// round stays in the history, and a search looks at all its designs before each
/// new one.
pub(crate) const MOST_ROUNDS: usize = 10_000;
pub(crate) const MOST_DESIGNS: usize = 1_000;

pub(crate) fn refused<T>(why: String) -> Result<T, GraphError> {
    Err(GraphError(why))
}

impl<'a> Plan<'a> {
    /// Else why the graph cannot run at all.
    pub(crate) fn of(
        graph: &'a DesignGraph,
        blocks: &'a Blocks,
        world: &dyn World,
    ) -> Result<Self, GraphError> {
        if let Some(c) = circle(graph.graph(), blocks) {
            return refused(format!("{c}: one of its wires has to be a feedback wire"));
        }
        let with = |role| graph.with_role(blocks, role);
        let one = |role, name: &str| {
            let mut all = with(role).map(|n| n.id);
            match (all.next(), all.next()) {
                (_, Some(_)) => refused(format!("a graph has one {name} block at most")),
                (first, None) => Ok(first),
            }
        };
        let repeat = one(Role::Repeat, "Repeat")?;
        let search = one(Role::Search, "Goal Search")?;
        if search.is_some() && !(repeat.is_none() && graph.feedback.is_empty()) {
            return refused(
                "Goal Search chooses the designs and ends by itself: take out the feedback wires and the Repeat block".into(),
            );
        }
        let mut now = BTreeMap::new();
        for n in with(Role::Variable) {
            let of = dimension(n);
            // An empty one is named by the round, with its block.
            if !of.is_empty() {
                let value = world.now(&of);
                let value = value.and_then(|v| match v.is_finite() {
                    true => Ok(v),
                    false => Err(format!("its value in the model, {v}, is no finite number")),
                });
                let value = value.or_else(|why| refused(format!("variable {}: {why}", n.id)))?;
                now.insert(n.id, value);
            }
        }
        let ask = |n: &Node| Ask {
            block: n.ty.clone(),
            options: n.options.clone(),
        };
        Ok(Plan {
            graph,
            blocks,
            variables: with(Role::Variable).map(|n| n.id).collect(),
            asks: with(Role::Ask).map(|n| (n.id, ask(n))).collect(),
            tasks: in_order(graph, blocks),
            repeat,
            search,
            now,
        })
    }
}

/// The blocks the world computes, in the order they are computed in.
fn in_order(graph: &DesignGraph, blocks: &Blocks) -> Vec<NodeId> {
    let is_task = |id: &NodeId| {
        let node = graph.graph().node(*id);
        node.is_some_and(|n| blocks.role(&n.ty) == Some(Role::Task))
    };
    let (order, _) = kangal_artisan::exec::order(graph.graph());
    order.into_iter().filter(is_task).collect()
}

/// The setting `name` of `node` as a number, else `usual`.
pub(crate) fn number(node: Option<&Node>, name: &str, usual: f64) -> f64 {
    let own = node.and_then(|n| n.options.get(name)?.as_number());
    own.filter(|v| v.is_finite()).unwrap_or(usual)
}

/// The setting `most` of `node`, else `usual`; more than `limit` is refused with
/// the block's name `title`.
pub(crate) fn most(
    node: Option<&Node>,
    title: &str,
    usual: i64,
    limit: usize,
) -> Result<usize, GraphError> {
    let own = number(node, "most", usual as f64).max(1.0);
    if own > limit as f64 {
        let id = node.map_or_else(String::new, |n| format!(" {}", n.id));
        return refused(format!(
            "{title}{id}: at most {own} is too many; it can be {limit}"
        ));
    }
    Ok(own as usize)
}
