// SPDX-License-Identifier: AGPL-3.0-or-later
//! What depends on what within a round. Besides the wires, every block that
//! asks for a result or has one computed depends on every variable: through the design.

use crate::blocks::{Blocks, Role};
use kangal_artisan::{Graph, NodeId};
use std::collections::BTreeSet;
use std::fmt;

/// A circle within a round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Circle {
    /// Of wires alone.
    Wires,
    /// The value of this variable depends on a result of the design made
    /// with it.
    Design { variable: NodeId, result: NodeId },
}

impl fmt::Display for Circle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Circle::Wires => write!(f, "the wire closes a circle"),
            Circle::Design { variable, result } => write!(
                f,
                "variable {variable} would depend on result {result}, which is computed from the design made with it"
            ),
        }
    }
}

fn of_role(graph: &Graph, blocks: &Blocks, role: Role) -> Vec<NodeId> {
    let nodes = graph.nodes.iter();
    let own = nodes.filter(|n| blocks.role(&n.ty) == Some(role));
    own.map(|n| n.id).collect()
}

/// The blocks that lead to those in `ends` by wires, `ends` included.
pub(crate) fn leading_to(graph: &Graph, ends: &[NodeId]) -> BTreeSet<NodeId> {
    let mut seen = BTreeSet::new();
    let mut open = ends.to_vec();
    while let Some(id) = open.pop() {
        if seen.insert(id) {
            let into = graph.wires.iter().filter(|w| w.to.node == id);
            open.extend(into.map(|w| w.from.node));
        }
    }
    seen
}

/// A circle within a round of `graph`, if there is one.
pub(crate) fn circle(graph: &Graph, blocks: &Blocks) -> Option<Circle> {
    if !kangal_artisan::exec::order(graph).1.is_empty() {
        return Some(Circle::Wires);
    }
    let mut asks = of_role(graph, blocks, Role::Ask);
    asks.extend(of_role(graph, blocks, Role::Task));
    let variables = of_role(graph, blocks, Role::Variable);
    variables.into_iter().find_map(|variable| {
        let before = leading_to(graph, &[variable]);
        let result = asks.iter().find(|a| before.contains(a))?;
        Some(Circle::Design {
            variable,
            result: *result,
        })
    })
}

/// The part of `graph` that gives the variables their values.
pub(crate) fn first_part(graph: &Graph, variables: &[NodeId]) -> Graph {
    let own = leading_to(graph, variables);
    Graph {
        nodes: (graph.nodes.iter())
            .filter(|n| own.contains(&n.id))
            .cloned()
            .collect(),
        wires: (graph.wires.iter())
            .filter(|w| own.contains(&w.from.node) && own.contains(&w.to.node))
            .cloned()
            .collect(),
        outputs: Vec::new(),
        next_id: graph.next_id,
    }
}
