// SPDX-License-Identifier: AGPL-3.0-or-later
//! A drawn graph as the time engine takes it.

use super::digital::{asked, Asked};
use super::{
    digital::FOUND, models, packed::Wanted, registry, sort, wrong_wire, Given, Joints, LOOK, MARK,
    PACKED,
};
use crate::diagram::{Diagram, Feed, Placed};
use crate::outside::Outside;
use crate::BlockError;
use kangal_artisan::value::{convert, Value, ValueType};
use kangal_artisan::{GraphDoc, Node, NodeId};
use kangal_packed::together::Member;
use std::collections::BTreeMap;

/// Starts a packed model, or says why not: the model with the numbers it has
/// for the inputs and the outputs that were asked for.
pub type Open<'a> =
    &'a mut dyn FnMut(&Wanted) -> Result<(Box<dyn Member>, Vec<usize>, Vec<usize>), String>;

/// A diagram with what is looked at in it.
pub struct Seen {
    pub diagram: Diagram,
    /// Names, and which output of which block.
    pub looks: Vec<(String, (usize, usize))>,
    /// Where loops are opened.
    pub marks: Vec<(String, usize)>,
    /// Where signals are read for a system to be found from them.
    pub pairs: Vec<(String, usize, Asked)>,
}

fn name(doc: &GraphDoc, node: &Node) -> String {
    if let Some(own) = doc.layout.names.get(&node.id) {
        return own.clone();
    }
    let def = registry().get(&node.ty);
    let title = def.map_or(node.ty.as_str(), |d| d.title);
    format!("{title} {}", node.id)
}

/// Reads `doc`. `open` is asked for each packed model in it.
pub fn read(doc: &GraphDoc, open: Open) -> Result<Seen, BlockError> {
    let graph = &doc.graph;
    let mut place = BTreeMap::new();
    for (i, n) in graph.nodes.iter().enumerate() {
        if place.insert(n.id, i).is_some() {
            return BlockError::drawn(format!("there are two blocks {}", n.id));
        }
    }
    for w in &graph.wires {
        if let Some(why) = wrong_wire(graph, w) {
            return BlockError::drawn(why);
        }
    }
    let mut out = Seen {
        diagram: Diagram::default(),
        looks: Vec::new(),
        marks: Vec::new(),
        pairs: Vec::new(),
    };
    for (i, node) in graph.nodes.iter().enumerate() {
        let name = name(doc, node);
        let Some(def) = registry().of(node) else {
            return BlockError::drawn(format!("{name}: this version has no such block"));
        };
        let own = sort(&node.ty);
        let joints = own.map_or(Joints::None, |s| s.joints);
        let mut inputs = Vec::new();
        let ports = def.inputs.iter();
        for port in ports.filter(|p| joints.at_input(p.name).is_none()) {
            let mut wires = graph.wires.iter();
            let wire = wires.find(|w| w.to.node == node.id && w.to.port == port.name);
            let feed = match wire {
                Some(w) => source(graph.node(w.from.node), &place, &w.from.port),
                None => typed(node, port.name, port.default.as_ref()).map(Feed::Value),
            };
            let Some(feed) = feed else {
                let why = "has no wire and no number";
                return BlockError::drawn(format!("{name}: its input {} {why}", port.name));
            };
            inputs.push(feed);
        }
        let part = match own {
            Some(sort) => (sort.make)(&Given {
                node,
                sort,
                name: &name,
            })?,
            None if node.ty == PACKED => {
                let wanted = Wanted::of(node, &name)?;
                let refused = |why: String| BlockError::Drawn(format!("{name}: {why}"));
                let (member, takes, gives) = open(&wanted).map_err(refused)?;
                Box::new(Outside::new(member, takes, gives, wanted.beat)?)
            }
            None => match models::part(node, &name)? {
                Some(own) => own,
                None => {
                    return BlockError::drawn(format!("{name}: this version has no such block"));
                }
            },
        };
        match node.ty.as_str() {
            LOOK => out.looks.push((name.clone(), (i, 0))),
            MARK => out.marks.push((name.clone(), i)),
            FOUND => out.pairs.push((name.clone(), i, asked(node, &name)?)),
            _ => {}
        }
        out.diagram.parts.push(Placed { name, part, inputs });
    }
    for w in &graph.wires {
        let side = |id: NodeId| Some((*place.get(&id)?, sort(&graph.node(id)?.ty)?.joints));
        let (Some((a, ja)), Some((b, jb))) = (side(w.from.node), side(w.to.node)) else {
            continue;
        };
        let ends = (ja.at_output(&w.from.port), jb.at_input(&w.to.port));
        if let (Some((ka, _)), Some((kb, _))) = ends {
            // A block of one joint wired to itself says nothing new.
            if (a, ka) != (b, kb) {
                out.diagram.join((a, ka), (b, kb));
            }
        }
    }
    Ok(out)
}

/// Output `port` of `node` as a feed; numbers alone are counted.
fn source(node: Option<&Node>, place: &BTreeMap<NodeId, usize>, port: &str) -> Option<Feed> {
    let node = node?;
    let def = registry().of(node)?;
    let joints = sort(&node.ty).map_or(Joints::None, |s| s.joints);
    let mut numbers = (def.outputs.iter()).filter(|p| joints.at_output(p.name).is_none());
    let at = numbers.position(|p| p.name == port)?;
    Some(Feed::From(*place.get(&node.id)?, at))
}

fn typed(node: &Node, port: &str, usual: Option<&Value>) -> Option<f64> {
    let own = node.constants.get(port).and_then(|v| v.first());
    match convert(own.or(usual)?, ValueType::Number) {
        Ok(Value::Number(v)) => Some(v).filter(|v| v.is_finite()),
        _ => None,
    }
}
