// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wires of a diagram. Other than in a graph that is computed once, they may
//! go round: that is what a loop is.

use super::{name_of, registry, sort, Joints};
use crate::part::Domain;
use kangal_artisan::value::{can_convert, ValueType};
use kangal_artisan::{Graph, Node, PortRef, Wire};

/// What a port is: a number, or a joint of a sort.
#[derive(Clone, Copy, PartialEq)]
enum Is {
    Number(ValueType),
    Joint(Domain),
}

fn joints(node: &Node) -> Joints {
    sort(&node.ty).map_or(Joints::None, |s| s.joints)
}

fn output(node: &Node, port: &str) -> Option<Is> {
    let def = registry().of(node)?;
    let own = def.output(port)?;
    Some(match joints(node).at_output(port) {
        Some((_, d)) => Is::Joint(d),
        None => Is::Number(own.ty),
    })
}

fn input(node: &Node, port: &str) -> Option<Is> {
    let def = registry().of(node)?;
    let own = def.input(port)?;
    Some(match joints(node).at_input(port) {
        Some((_, d)) => Is::Joint(d),
        None => Is::Number(own.ty),
    })
}

/// Why `wire` cannot be in `graph`; none: it can. It is not looked for among
/// those that are there.
pub fn wrong_wire(graph: &Graph, wire: &Wire) -> Option<String> {
    let node = |p: &PortRef| graph.node(p.node).ok_or(p.node);
    let (a, b) = match (node(&wire.from), node(&wire.to)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(n), _) | (_, Err(n)) => return Some(format!("there is no node {n}")),
    };
    let Some(from) = output(a, &wire.from.port) else {
        return Some(format!("{} is no output of {}", wire.from.port, a.ty));
    };
    let Some(to) = input(b, &wire.to.port) else {
        return Some(format!("{} is no input of {}", wire.to.port, b.ty));
    };
    match (from, to) {
        (Is::Number(x), Is::Number(y)) if !can_convert(x, y) => {
            Some(format!("{} cannot go into {}", wire.from, wire.to))
        }
        (Is::Number(_), Is::Number(_)) => {
            let mut all = graph.wires.iter();
            let other = all.find(|w| w.to == wire.to && w.from != wire.from);
            other.map(|w| {
                format!(
                    "{} has a wire from {}: it takes one number",
                    wire.to, w.from
                )
            })
        }
        (Is::Joint(x), Is::Joint(y)) if x == y => None,
        (Is::Joint(x), Is::Joint(y)) => Some(format!(
            "{} is {} and {} is {}",
            wire.from,
            name_of(x),
            wire.to,
            name_of(y)
        )),
        _ => Some(format!(
            "a number and a joint cannot be wired: {} and {}",
            wire.from, wire.to
        )),
    }
}

/// Wires `from` to `to`.
pub fn connect(graph: &mut Graph, from: PortRef, to: PortRef) -> Result<(), String> {
    let wire = Wire { from, to };
    if graph.wires.contains(&wire) {
        return Err(format!("{} is already wired to {}", wire.from, wire.to));
    }
    if let Some(why) = wrong_wire(graph, &wire) {
        return Err(why);
    }
    graph.wires.push(wire);
    Ok(())
}

/// What block `node` still lacks, by the names of its ports.
pub fn lacks(graph: &Graph, node: &Node) -> Vec<&'static str> {
    let Some(def) = registry().of(node) else {
        return Vec::new();
    };
    let is_open = |port: &&kangal_artisan::PortSpec| {
        let to = |w: &Wire| w.to.node == node.id && w.to.port == port.name;
        port.default.is_none()
            && !port.optional
            && !node.constants.contains_key(port.name)
            && !graph.wires.iter().any(to)
    };
    def.inputs.iter().filter(is_open).map(|p| p.name).collect()
}
