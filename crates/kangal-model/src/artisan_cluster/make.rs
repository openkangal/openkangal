// SPDX-License-Identifier: AGPL-3.0-or-later
//! Making a cluster of blocks of a graph: the wires that ran into them and
//! out of them become its ports.

use super::{stays_outside, Definition, Outlet, CLUSTER, DEFINITION, MAX_NAME, MAX_PORTS};
use crate::artisan::{registry, Fragment};
use kangal_artisan::{Graph, GraphDoc, Node, NodeId, PortRef, Wire};

/// The free id after those of `g`.
pub(super) fn next_id(g: &Graph) -> Result<u32, String> {
    let last = g.nodes.iter().map(|n| n.id.0).max();
    let next = last.map_or(Some(1), |n| n.checked_add(1));
    next.ok_or_else(|| "the graph has used every node id".into())
}

/// A port of the blocks inside, and what it is to be called.
type Named = (PortRef, String);

/// The outlets for `ports`; those of one name are numbered.
fn outlets(ports: Vec<Named>) -> Vec<Outlet> {
    let mut out: Vec<Outlet> = Vec::new();
    for (port, wish) in ports {
        let wish: String = wish.trim().chars().take(MAX_NAME - 6).collect();
        let mut name = wish.clone();
        let mut k = 2;
        while out.iter().any(|o| o.name == name) {
            name = format!("{wish} {k}");
            k += 1;
        }
        out.push(Outlet { name, port });
    }
    out
}

fn push_once(list: &mut Vec<Named>, port: &PortRef, name: Option<String>) {
    if !list.iter().any(|(p, _)| p == port) {
        let name = name.unwrap_or_else(|| port.port.clone());
        list.push((port.clone(), name));
    }
}

/// The ports of the blocks `inside` that the rest of the graph takes from or
/// gives to: inputs, then outputs. Without one, the outputs nothing takes. A
/// block somebody gave a name lends it to the port.
fn crossing(g: &GraphDoc, inside: &dyn Fn(NodeId) -> bool) -> [Vec<Named>; 2] {
    let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
    let name = |p: &PortRef| {
        let own = g.layout.names.get(&p.node)?;
        let def = g.graph.node(p.node).and_then(|n| registry().of(n));
        // One of several outputs is told by its own name too.
        Some(match def.is_some_and(|d| d.outputs.len() > 1) {
            true => format!("{own} {}", p.port),
            false => own.clone(),
        })
    };
    for w in &g.graph.wires {
        match (inside(w.from.node), inside(w.to.node)) {
            (false, true) => push_once(&mut inputs, &w.to, name(&w.from)),
            (true, false) => push_once(&mut outputs, &w.from, name(&w.from)),
            _ => {}
        }
    }
    for o in g.graph.outputs.iter().filter(|o| inside(o.from.node)) {
        push_once(&mut outputs, &o.from, Some(o.name.clone()));
    }
    if outputs.is_empty() {
        for n in g.graph.nodes.iter().filter(|n| inside(n.id)) {
            for o in registry().of(n).iter().flat_map(|d| &d.outputs) {
                let port = PortRef::new(n.id, o.name);
                if !g.graph.wires.iter().any(|w| w.from == port) {
                    push_once(&mut outputs, &port, name(&port));
                }
            }
        }
        outputs.truncate(MAX_PORTS);
    }
    [inputs, outputs]
}

/// Puts the blocks `nodes` into a cluster named `name`; what reads or writes
/// the part stays beside it, wired to it.
pub(super) fn make(g: &mut GraphDoc, nodes: &[NodeId], name: &str) -> Result<NodeId, String> {
    let chosen = g.graph.nodes.iter().filter(|n| nodes.contains(&n.id));
    let (out, own): (Vec<_>, Vec<_>) = chosen.partition(|n| stays_outside(&n.ty));
    if own.is_empty() {
        return Err(match out.is_empty() {
            true => "a cluster needs a block".into(),
            false => "blocks that read or write the part stay outside a cluster: choose others too"
                .into(),
        });
    }
    let own: Vec<NodeId> = own.iter().map(|n| n.id).collect();
    let inside = |id: NodeId| own.contains(&id);
    let [inputs, outputs] = crossing(g, &inside);
    let definition = Definition {
        blocks: Fragment::of(g, &own),
        inputs: outlets(inputs),
        outputs: outlets(outputs),
        ..Definition::default()
    };
    definition.check()?;
    let id = NodeId(next_id(&g.graph)?);
    let of = |list: &[Outlet], p: &PortRef| {
        let own = list.iter().find(|o| o.port == *p).expect("crosses");
        PortRef::new(id, &own.name)
    };
    let mut wires: Vec<Wire> = Vec::new();
    for mut w in g.graph.wires.drain(..) {
        match (inside(w.from.node), inside(w.to.node)) {
            (true, true) => continue,
            (false, false) => {}
            (false, true) => w.to = of(&definition.inputs, &w.to),
            (true, false) => w.from = of(&definition.outputs, &w.from),
        }
        wires.push(w);
    }
    g.graph.wires = wires;
    for o in g.graph.outputs.iter_mut().filter(|o| inside(o.from.node)) {
        o.from = of(&definition.outputs, &o.from);
    }
    // It stands in the middle of what it holds.
    let places: Vec<[f32; 2]> = definition.blocks.positions.values().copied().collect();
    let count = places.len().max(1) as f32;
    let middle = places.iter().fold([0.0, 0.0], |m, p| {
        [m[0] + p[0] / count, m[1] + p[1] / count]
    });
    let mut cluster = Node::new(id, CLUSTER);
    let written = definition.written();
    cluster.options.insert(DEFINITION.into(), written);
    g.graph.nodes.retain(|n| !inside(n.id));
    g.graph.nodes.push(cluster);
    if !places.is_empty() {
        let middle = middle.map(|x: f32| x.round());
        g.layout.positions.insert(id, middle);
    }
    if !name.trim().is_empty() {
        g.layout.names.insert(id, name.trim().to_owned());
    }
    g.tidy_layout();
    Ok(id)
}
