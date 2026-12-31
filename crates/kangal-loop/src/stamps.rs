// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which blocks are out of date: a stamp for each block, made of all it
//! depends on.

use crate::blocks::{Blocks, Role};
use crate::graph::DesignGraph;
use crate::world::{Ask, Setting, World};
use kangal_artisan::hash::Fnv;
use kangal_artisan::{Matching, Node, NodeId, PortRef};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Stamps(BTreeMap<NodeId, u64>);

impl Stamps {
    /// Of the blocks as they are now.
    pub fn of(graph: &DesignGraph, blocks: &Blocks, world: &dyn World) -> Stamps {
        let own: BTreeMap<NodeId, u64> = (graph.graph().nodes.iter())
            .map(|n| (n.id, own_stamp(graph, blocks, world, n)))
            .collect();
        let feeders = feeders(graph, blocks);
        let of = |id: &NodeId| {
            let mut h = Fnv::new();
            for from in before(*id, &feeders) {
                h.u64(u64::from(from.0));
                h.u64(own.get(&from).copied().unwrap_or(0));
            }
            (*id, h.finish())
        };
        Stamps(own.keys().map(of).collect())
    }

    /// The blocks of `now` that are not as they were here.
    pub fn out_of_date(&self, now: &Stamps) -> BTreeSet<NodeId> {
        let changed = now.0.iter().filter(|(id, s)| self.0.get(id) != Some(s));
        changed.map(|(id, _)| *id).collect()
    }
}

/// The blocks each block takes something from, in this round or the one
/// before.
fn feeders(graph: &DesignGraph, blocks: &Blocks) -> BTreeMap<NodeId, Vec<NodeId>> {
    let mut out: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
    for w in &graph.graph().wires {
        out.entry(w.to.node).or_default().push(w.from.node);
    }
    for f in &graph.feedback {
        out.entry(f.to.node).or_default().push(f.from.node);
    }
    let variables: Vec<NodeId> = graph
        .with_role(blocks, Role::Variable)
        .map(|n| n.id)
        .collect();
    let asks = graph.with_role(blocks, Role::Ask);
    for own in asks.chain(graph.with_role(blocks, Role::Task)) {
        out.entry(own.id).or_default().extend(&variables);
    }
    out
}

fn before(id: NodeId, feeders: &BTreeMap<NodeId, Vec<NodeId>>) -> BTreeSet<NodeId> {
    let mut seen = BTreeSet::new();
    let mut open = vec![id];
    while let Some(id) = open.pop() {
        if seen.insert(id) {
            open.extend(feeders.get(&id).into_iter().flatten());
        }
    }
    seen
}

/// Of the block alone: its settings, where its wires come from, and what it
/// reads of the world.
fn own_stamp(graph: &DesignGraph, blocks: &Blocks, world: &dyn World, node: &Node) -> u64 {
    let mut h = Fnv::new();
    h.str(&node.ty);
    let ends = matches!(blocks.role(&node.ty), Some(Role::Repeat | Role::Search));
    // More rounds, or a search that asks for slopes as well, make none of
    // those that were run wrong, nor does another look at the best of them.
    let is_after = |name: &str| ends && matches!(name, "most" | "slopes" | crate::goal::FINER);
    let options = node.options.iter().filter(|o| !is_after(o.0));
    for (name, v) in options {
        h.str(name);
        v.hash(&mut h);
    }
    for (port, values) in &node.constants {
        h.str(port);
        h.u64(values.len() as u64);
        values.iter().for_each(|v| v.hash(&mut h));
    }
    for (port, f) in &node.flags {
        h.str(port);
        let all = [f.graft, f.flatten, f.simplify, f.reverse];
        all.iter().for_each(|on| h.u64(u64::from(*on)));
    }
    h.u64(match node.matching {
        Matching::Longest => 0,
        Matching::Shortest => 1,
        Matching::Cross => 2,
    });
    h.u64(u64::from(node.by_order));
    let port = |h: &mut Fnv, p: &PortRef| {
        h.u64(u64::from(p.node.0));
        h.str(&p.port);
    };
    let mut wires: Vec<_> = graph
        .graph()
        .wires
        .iter()
        .filter(|w| w.to.node == node.id)
        .collect();
    wires.sort();
    for w in wires {
        port(&mut h, &w.from);
        h.str(&w.to.port);
    }
    for f in graph.feedback.iter().filter(|f| f.to.node == node.id) {
        port(&mut h, &f.from);
        h.str(&f.to.port);
        f.start.iter().for_each(|v| v.hash(&mut h));
    }
    match blocks.role(&node.ty) {
        Some(Role::Ask) => h.u64(world.stamp(&dimensions(graph, blocks))),
        // The values of the variables count with their own blocks.
        Some(Role::Task) => {
            let varied = dimensions(graph, blocks).into_iter();
            let settings: Vec<Setting> = varied.map(|of| Setting { of, value: 0.0 }).collect();
            let ask = Ask {
                block: node.ty.clone(),
                options: node.options.clone(),
            };
            h.u64(world.stamp_of(&settings, &ask));
        }
        Some(Role::Variable) if !is_given(graph, node) => {
            h.f64(world.now(&dimension(node)).unwrap_or(f64::NAN));
        }
        _ => {}
    }
    h.finish()
}

/// Has variable `node` a value of its own, not that of the model?
pub(crate) fn is_given(graph: &DesignGraph, node: &Node) -> bool {
    let to = |p: &PortRef| p.node == node.id;
    let typed = node.constants.values().any(|v| !v.is_empty());
    typed
        || graph.graph().wires.iter().any(|w| to(&w.to))
        || graph.feedback.iter().any(|f| to(&f.to))
}

/// The dimension a variable stands for.
pub(crate) fn dimension(node: &Node) -> String {
    node.options
        .get("of")
        .map_or_else(String::new, |v| v.to_string())
}

pub(crate) fn dimensions(graph: &DesignGraph, blocks: &Blocks) -> Vec<String> {
    let variables = graph.with_role(blocks, Role::Variable);
    let mut out: Vec<String> = variables.map(dimension).collect();
    out.sort();
    out
}
