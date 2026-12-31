// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks taken out of a graph: what a copy holds until it is pasted, what a
//! cluster and a file of blocks keep (docs/design/artisan-core.md §13, §19).

use kangal_artisan::graph::Group;
use kangal_artisan::{GraphDoc, Node, NodeId, Wire};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Nodes copied from a graph with the wires among them and where they were
/// drawn: what a copy holds until it is pasted.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fragment {
    pub nodes: Vec<Node>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wires: Vec<Wire>,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "kangal_artisan::place::read_places"
    )]
    pub positions: BTreeMap<NodeId, [f32; 2]>,
    /// The canvas groups that lie wholly within the copy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
    /// The names given to the nodes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<NodeId, String>,
}

impl Fragment {
    /// The top left corner of its places.
    pub fn corner(&self) -> Option<[f32; 2]> {
        let places = self.positions.values().copied();
        places.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1])])
    }

    /// The nodes `ids` of `g` (in the graph's order), the wires that run
    /// between two of them and their places. Unknown ids are left out.
    pub fn of(g: &GraphDoc, ids: &[NodeId]) -> Fragment {
        let nodes: Vec<Node> = g
            .graph
            .nodes
            .iter()
            .filter(|n| ids.contains(&n.id))
            .cloned()
            .collect();
        let has = |id: NodeId| nodes.iter().any(|n| n.id == id);
        let wires = g
            .graph
            .wires
            .iter()
            .filter(|w| has(w.from.node) && has(w.to.node))
            .cloned()
            .collect();
        let positions = g
            .layout
            .positions
            .iter()
            .filter(|(id, _)| has(**id))
            .map(|(id, at)| (*id, *at))
            .collect();
        let groups = g
            .layout
            .groups
            .iter()
            .filter(|x| !x.nodes.is_empty() && x.nodes.iter().all(|n| has(*n)))
            .cloned()
            .collect();
        let names = g
            .layout
            .names
            .iter()
            .filter(|(id, _)| has(**id))
            .map(|(id, name)| (*id, name.clone()))
            .collect();
        Fragment {
            nodes,
            wires,
            positions,
            groups,
            names,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// All of `g`, but for what it publishes.
    pub fn whole(g: &GraphDoc) -> Fragment {
        let ids: Vec<NodeId> = g.graph.nodes.iter().map(|n| n.id).collect();
        Fragment::of(g, &ids)
    }
}
