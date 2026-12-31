// SPDX-License-Identifier: AGPL-3.0-or-later
//! Putting the blocks of a cluster in place: for good (Open Cluster), and
//! before a run. There its node stays behind the blocks and passes their
//! results on, so the wires and the report of the graph stay as drawn.

use super::make::next_id;
use super::{definition, Definition, Inner, PASSES};
use kangal_artisan::{Graph, GraphDoc, Node, NodeId, PortRef, Value, Wire};
use std::collections::BTreeMap;

/// How deep clusters may lie within one another.
const MAX_DEPTH: usize = 8;
/// The most blocks a graph may have with its clusters opened.
const MAX_NODES: usize = 20_000;

/// The id each block of a cluster has in the graph it was put into.
type Ids = BTreeMap<NodeId, NodeId>;

/// Sets `what` of the block `n`.
pub(super) fn give(n: &mut Node, what: &Inner, v: Value) {
    match what {
        Inner::Option(name) => {
            n.options.insert(name.clone(), v);
        }
        Inner::Input(name) => {
            n.constants.insert(name.clone(), vec![v]);
        }
    }
}

/// The blocks of `d` with their new ids, the values and flags given to the
/// cluster `n` at its ports, and its settings.
fn blocks(n: &Node, d: &Definition, ids: &Ids) -> Vec<Node> {
    let mut out: Vec<Node> = d.blocks.nodes.clone();
    fn of(out: &mut [Node], id: NodeId) -> Option<&mut Node> {
        out.iter_mut().find(|n| n.id == id)
    }
    for o in &d.inputs {
        let Some(own) = of(&mut out, o.port.node) else {
            continue;
        };
        let port = &o.port.port;
        if let Some(v) = n.constants.get(&o.name) {
            own.constants.insert(port.clone(), v.clone());
        }
        if let Some(f) = n.flags.get(&o.name) {
            own.flags.insert(port.clone(), *f);
        }
    }
    for s in &d.settings {
        if let (Some(v), Some(own)) = (n.options.get(&s.name), of(&mut out, s.node)) {
            give(own, &s.of, v.clone());
        }
    }
    out.iter_mut().for_each(|n| n.id = ids[&n.id]);
    out
}

/// Puts the blocks of the cluster `id` into `g` and wires them to what the
/// cluster's inputs are wired to. Gives their new ids, and by its name the
/// port behind each output.
fn insert(
    g: &mut Graph,
    id: NodeId,
    d: &Definition,
) -> Result<(Ids, Vec<(String, PortRef)>), String> {
    let first = next_id(g)?;
    if first.checked_add(d.blocks.nodes.len() as u32).is_none() {
        return Err("the graph has used every node id".into());
    }
    let own = d.blocks.nodes.iter().enumerate();
    let ids: Ids = own.map(|(k, n)| (n.id, NodeId(first + k as u32))).collect();
    let new = |p: &PortRef| {
        let node = ids.get(&p.node).ok_or("the cluster is damaged")?;
        Ok::<_, String>(PortRef::new(*node, &p.port))
    };
    let cluster = g.node(id).ok_or("there is no such cluster")?;
    let mut nodes = blocks(cluster, d, &ids);
    let mut wires: Vec<Wire> = Vec::new();
    for w in &d.blocks.wires {
        wires.push(Wire {
            from: new(&w.from)?,
            to: new(&w.to)?,
        });
    }
    for o in &d.inputs {
        let to = new(&o.port)?;
        let outside = PortRef::new(id, &o.name);
        let own = g.wires.iter().filter(|w| w.to == outside);
        wires.extend(own.map(|w| Wire {
            from: w.from.clone(),
            to: to.clone(),
        }));
    }
    let behind = (d.outputs.iter()).map(|o| Ok((o.name.clone(), new(&o.port)?)));
    let behind = behind.collect::<Result<Vec<_>, String>>()?;
    g.nodes.append(&mut nodes);
    g.wires.append(&mut wires);
    g.wires.retain(|w| w.to.node != id);
    Ok((ids, behind))
}

/// Puts the blocks of the cluster `id` back into the graph.
pub(super) fn open(g: &mut GraphDoc, id: NodeId) -> Result<(), String> {
    let d = definition(&g.graph, id)?;
    let (ids, behind) = insert(&mut g.graph, id, &d)?;
    for (name, from) in behind {
        let outside = PortRef::new(id, &name);
        for w in g.graph.wires.iter_mut().filter(|w| w.from == outside) {
            w.from = from.clone();
        }
        for o in g.graph.outputs.iter_mut().filter(|o| o.from == outside) {
            o.from = from.clone();
        }
    }
    // What is left leads to outputs the cluster no longer had.
    g.graph.remove_node(id).map_err(|e| e.0)?;
    for (old, new) in &ids {
        if let Some(at) = d.blocks.positions.get(old) {
            g.layout.positions.insert(*new, *at);
        }
        if let Some(name) = d.blocks.names.get(old) {
            g.layout.names.insert(*new, name.clone());
        }
    }
    for mut group in d.blocks.groups.iter().cloned() {
        let nodes = group.nodes.iter();
        group.nodes = nodes.filter_map(|n| ids.get(n).copied()).collect();
        g.layout.groups.push(group);
    }
    g.layout.notes.extend(d.notes.iter().cloned());
    g.tidy_layout();
    Ok(())
}

/// Puts the blocks of every cluster of `graph` in place; one that cannot be
/// opened is left as it is and says so. Notes the ids of each in `seen`.
fn expand(graph: &mut Graph, seen: &mut BTreeMap<NodeId, Ids>) {
    for _ in 0..MAX_DEPTH {
        let clusters = graph.nodes.iter();
        let found: Vec<_> = clusters
            .filter_map(|n| Some((n.id, Definition::of(n)?)))
            .collect();
        if found.is_empty() {
            return;
        }
        for (id, d) in found {
            if graph.nodes.len() + d.blocks.nodes.len() > MAX_NODES {
                return;
            }
            let Ok((ids, behind)) = insert(graph, id, &d) else {
                return;
            };
            seen.insert(id, ids);
            let names: Vec<&String> = behind.iter().map(|b| &b.0).collect();
            let names = serde_json::to_string(&names).expect("names");
            graph.wires.extend(behind.iter().map(|(name, from)| Wire {
                from: from.clone(),
                to: PortRef::new(id, name),
            }));
            let n = graph.node_mut(id).expect("it stays");
            n.options.clear();
            n.options.insert(PASSES.into(), Value::Text(names));
            n.flags.clear();
            n.constants.clear();
        }
    }
}

/// `graph` with every cluster replaced by its blocks. The cluster's node
/// stays: what its blocks give is wired to its inputs, and it passes them on.
pub(crate) fn expanded(mut graph: Graph) -> Graph {
    expand(&mut graph, &mut BTreeMap::new());
    graph
}

/// Where the blocks inside the clusters `path` (each within the one before)
/// are when `graph` runs: the id there of each.
pub fn places(graph: &Graph, path: &[NodeId]) -> Option<Ids> {
    let mut seen = BTreeMap::new();
    expand(&mut graph.clone(), &mut seen);
    let (first, deeper) = path.split_first()?;
    let mut ids = seen.get(first)?;
    for id in deeper {
        ids = seen.get(ids.get(id)?)?;
    }
    Some(ids.clone())
}
