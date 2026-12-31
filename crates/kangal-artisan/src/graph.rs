// SPDX-License-Identifier: AGPL-3.0-or-later
//! The graph document: a semantic layer that is enough to evaluate, and a
//! layout layer for the canvas (artisan-core.md §3).
//!
//! ```json
//! {"graph": {"nodes": [{"id": 1, "type": "math.add@1",
//!                       "constants": {"b": [{"Number": 2.0}]}}],
//!            "wires": [{"from": {"node": 1, "port": "result"},
//!                       "to": {"node": 2, "port": "a"}}],
//!            "outputs": [{"id": 1, "name": "count", "kind": "number",
//!                         "from": {"node": 2, "port": "result"}}],
//!            "next_id": 3},
//!  "layout": {"positions": {"1": [0.0, 0.0]}}}
//! ```
//!
//! Agents and MCP edit only `graph`. A node whose type the program does not
//! know keeps every field as it was read and is written back unchanged.

use crate::node::{Matching, PortFlags};
use crate::registry::Registry;
use crate::value::{can_convert, Value};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// A node's id in its graph: never reused. Written as a number; read from
/// a number or from numeric text, because a map keyed by node ids (the
/// layout's positions and colours) reaches it as text when the graph is
/// read through a flattened or tagged container.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct NodeId(pub u32);

impl<'de> Deserialize<'de> for NodeId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Visit;
        impl serde::de::Visitor<'_> for Visit {
            type Value = NodeId;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a node id (a number or numeric text)")
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<NodeId, E> {
                u32::try_from(v)
                    .map(NodeId)
                    .map_err(|_| E::custom("node id out of range"))
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<NodeId, E> {
                u32::try_from(v)
                    .map(NodeId)
                    .map_err(|_| E::custom("node id out of range"))
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<NodeId, E> {
                v.parse::<u32>()
                    .map(NodeId)
                    .map_err(|_| E::custom("node id is not a number"))
            }
        }
        d.deserialize_any(Visit)
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A port of a node, by name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PortRef {
    pub node: NodeId,
    pub port: String,
}

impl PortRef {
    pub fn new(node: NodeId, port: &str) -> PortRef {
        PortRef {
            node,
            port: port.to_owned(),
        }
    }
}

impl fmt::Display for PortRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.node, self.port)
    }
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// One node of the semantic layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    /// `"<namespace>.<name>@<version>"`.
    #[serde(rename = "type")]
    pub ty: String,
    /// Values typed into inputs that have no wire, by port name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub constants: BTreeMap<String, Vec<Value>>,
    /// The node's own settings, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, Value>,
    /// Graft, flatten, simplify and reverse of inputs, by port name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub flags: BTreeMap<String, PortFlags>,
    /// How the items of matched branches pair up.
    #[serde(default, skip_serializing_if = "is_default")]
    pub matching: Matching,
    /// Branches pair by their order instead of their paths.
    #[serde(default, skip_serializing_if = "is_default")]
    pub by_order: bool,
}

impl Node {
    pub fn new(id: NodeId, ty: &str) -> Node {
        Node {
            id,
            ty: ty.to_owned(),
            constants: BTreeMap::new(),
            options: BTreeMap::new(),
            flags: BTreeMap::new(),
            matching: Matching::default(),
            by_order: false,
        }
    }
}

/// A wire from an output port to an input port.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Wire {
    pub from: PortRef,
    pub to: PortRef,
}

/// What a published output becomes in the part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputKind {
    /// A parameter of the feature, one per value.
    #[default]
    Number,
    /// A point of the feature, one per value.
    Point,
}

/// A published output: a named port whose values leave the graph.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Published {
    /// Never reused in the graph: what the part's names are made from, so
    /// a renamed output keeps its references.
    pub id: u32,
    pub name: String,
    pub kind: OutputKind,
    pub from: PortRef,
}

/// The semantic layer: all that evaluation needs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Graph {
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub outputs: Vec<Published>,
    /// The next node id and published output id.
    #[serde(default)]
    pub next_id: u32,
}

/// A group of nodes on the canvas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    pub nodes: Vec<NodeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<[u8; 3]>,
}

/// A text on the canvas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub text: String,
    #[serde(deserialize_with = "crate::place::read_nearest")]
    pub at: [f32; 2],
}

/// The layout layer: where things are drawn. Never read by evaluation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "crate::place::read_places"
    )]
    pub positions: BTreeMap<NodeId, [f32; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colours: BTreeMap<NodeId, [u8; 3]>,
    /// The names given to nodes, shown instead of their types' titles.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<NodeId, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
    /// The nodes whose geometry is not shown in the 3D view.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden: BTreeSet<NodeId>,
}

impl Layout {
    pub fn is_empty(&self) -> bool {
        *self == Layout::default()
    }

    /// Does something stand where no canvas reaches ([`crate::place`])?
    pub fn is_off_canvas(&self) -> bool {
        let notes = self.notes.iter().map(|n| n.at);
        let mut all = self.positions.values().copied().chain(notes);
        all.any(|at| !crate::place::is_on_canvas(at.map(f64::from)))
    }
}

/// The stored graph: both layers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GraphDoc {
    pub graph: Graph,
    #[serde(default, skip_serializing_if = "Layout::is_empty")]
    pub layout: Layout,
}

impl GraphDoc {
    /// Takes out what refers to nodes that are gone (a node removed through
    /// the semantic layer alone).
    pub fn tidy_layout(&mut self) {
        let alive: BTreeSet<NodeId> = self.graph.nodes.iter().map(|n| n.id).collect();
        self.layout.positions.retain(|id, _| alive.contains(id));
        self.layout.colours.retain(|id, _| alive.contains(id));
        self.layout.names.retain(|id, _| alive.contains(id));
        self.layout.hidden.retain(|id| alive.contains(id));
        for g in &mut self.layout.groups {
            g.nodes.retain(|id| alive.contains(id));
        }
        self.layout.groups.retain(|g| !g.nodes.is_empty());
    }
}

/// Why an edit was refused. The text is a sentence for people and agents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphError(pub String);

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn err<T>(text: impl Into<String>) -> Result<T, GraphError> {
    Err(GraphError(text.into()))
}

impl Graph {
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub fn output(&self, name: &str) -> Option<&Published> {
        self.outputs.iter().find(|o| o.name == name)
    }

    /// A fresh id for a node or a published output. Ids come from a file
    /// too, so the largest one may be `u32::MAX`: then no id is left and
    /// the edit is refused (never an overflow).
    fn next(&mut self) -> Result<u32, GraphError> {
        let used = self
            .nodes
            .iter()
            .map(|n| n.id.0)
            .chain(self.outputs.iter().map(|o| o.id))
            .max();
        let after_used = match used {
            Some(u) => u.checked_add(1),
            None => Some(1),
        };
        let Some(id) = after_used.map(|a| self.next_id.max(a).max(1)) else {
            return err("the graph has used every node id; no node or output can be added");
        };
        // `next_id` may stay at `u32::MAX` when it was just used: the
        // check above refuses the next edit.
        self.next_id = id.saturating_add(1);
        Ok(id)
    }

    /// Adds a node of type `ty`, which the registry must know.
    pub fn add_node(&mut self, reg: &Registry, ty: &str) -> Result<NodeId, GraphError> {
        if reg.get(ty).is_none() {
            return err(format!(
                "there is no node type '{ty}'; types: {}",
                reg.ids().collect::<Vec<_>>().join(", ")
            ));
        }
        let id = NodeId(self.next()?);
        self.nodes.push(Node::new(id, ty));
        Ok(id)
    }

    /// Removes a node with its wires and the outputs published from it.
    pub fn remove_node(&mut self, id: NodeId) -> Result<(), GraphError> {
        if self.node(id).is_none() {
            return err(format!("there is no node {id}"));
        }
        self.nodes.retain(|n| n.id != id);
        self.wires.retain(|w| w.from.node != id && w.to.node != id);
        self.outputs.retain(|o| o.from.node != id);
        Ok(())
    }

    /// Types `values` into input `port` of `node` (an empty list clears it).
    pub fn set_constant(
        &mut self,
        reg: &Registry,
        node: NodeId,
        port: &str,
        mut values: Vec<Value>,
    ) -> Result<(), GraphError> {
        let n = self
            .node(node)
            .ok_or_else(|| GraphError(format!("there is no node {node}")))?;
        if let Some(def) = reg.of(n) {
            let Some(spec) = def.input(port) else {
                return err(format!(
                    "node {node} ({}) has no input '{port}'; inputs: {}",
                    n.ty,
                    def.inputs
                        .iter()
                        .map(|p| p.name)
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            };
            if values.iter().any(|v| v.geometry().is_some()) {
                return err(format!(
                    "input '{port}' cannot be given a curve, surface or body as a constant: wire it from a node"
                ));
            }
            if let Some(v) = values.iter().find(|v| !can_convert(v.ty(), spec.ty)) {
                return err(format!(
                    "input '{port}' takes {}, not {}",
                    spec.ty.name(),
                    v.ty().name()
                ));
            }
            let kept = |v| crate::angle::kept(v, spec.ty, spec.summary);
            values = values.into_iter().map(kept).collect();
        }
        let n = self.node_mut(node).expect("checked above");
        if values.is_empty() {
            n.constants.remove(port);
        } else {
            n.constants.insert(port.to_owned(), values);
        }
        Ok(())
    }

    /// Sets option `name` of `node`.
    pub fn set_option(
        &mut self,
        reg: &Registry,
        node: NodeId,
        name: &str,
        mut value: Value,
    ) -> Result<(), GraphError> {
        let n = self
            .node(node)
            .ok_or_else(|| GraphError(format!("there is no node {node}")))?;
        if let Some(def) = reg.of(n) {
            let Some(spec) = def.options.iter().find(|o| o.name == name) else {
                return err(format!(
                    "node {node} ({}) has no option '{name}'; options: {}",
                    n.ty,
                    def.options
                        .iter()
                        .map(|o| o.name)
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            };
            if value.geometry().is_some() {
                return err(format!(
                    "option '{name}' cannot hold a curve, surface or body"
                ));
            }
            if !can_convert(value.ty(), spec.default.ty()) {
                return err(format!(
                    "option '{name}' takes {}, not {}",
                    spec.default.ty().name(),
                    value.ty().name()
                ));
            }
            value = crate::angle::kept(value, spec.default.ty(), spec.summary);
        }
        self.node_mut(node)
            .expect("checked above")
            .options
            .insert(name.to_owned(), value);
        Ok(())
    }

    /// Is `to` downstream of `from` (or the same node)?
    pub fn reaches(&self, from: NodeId, to: NodeId) -> bool {
        let mut seen = BTreeSet::new();
        let mut stack = vec![from];
        while let Some(n) = stack.pop() {
            if n == to {
                return true;
            }
            if seen.insert(n) {
                stack.extend(
                    self.wires
                        .iter()
                        .filter(|w| w.from.node == n)
                        .map(|w| w.to.node),
                );
            }
        }
        false
    }

    /// Wires output `from` to input `to`. Refused when a port is unknown,
    /// the types cannot convert, the wire is there already, or it would
    /// close a cycle.
    pub fn connect(
        &mut self,
        reg: &Registry,
        from: PortRef,
        to: PortRef,
    ) -> Result<(), GraphError> {
        let a = self
            .node(from.node)
            .ok_or_else(|| GraphError(format!("there is no node {}", from.node)))?;
        let b = self
            .node(to.node)
            .ok_or_else(|| GraphError(format!("there is no node {}", to.node)))?;
        if let (Some(da), Some(db)) = (reg.of(a), reg.of(b)) {
            let Some(out) = da.output(&from.port) else {
                return err(format!(
                    "node {} ({}) has no output '{}'; outputs: {}",
                    from.node,
                    a.ty,
                    from.port,
                    da.outputs
                        .iter()
                        .map(|p| p.name)
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            };
            let Some(inp) = db.input(&to.port) else {
                return err(format!(
                    "node {} ({}) has no input '{}'; inputs: {}",
                    to.node,
                    b.ty,
                    to.port,
                    db.inputs
                        .iter()
                        .map(|p| p.name)
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            };
            if !can_convert(out.ty, inp.ty) {
                return err(format!(
                    "{from} gives {}, which {to} cannot take ({})",
                    out.ty.name(),
                    inp.ty.name()
                ));
            }
        } else {
            return err("a missing node cannot be wired");
        }
        let wire = Wire { from, to };
        if self.wires.contains(&wire) {
            return err(format!("{} is already wired to {}", wire.from, wire.to));
        }
        if self.reaches(wire.to.node, wire.from.node) {
            return err(format!(
                "wiring {} to {} would make a cycle",
                wire.from, wire.to
            ));
        }
        self.wires.push(wire);
        Ok(())
    }

    /// Takes out the wire from `from` to `to`.
    pub fn disconnect(&mut self, from: &PortRef, to: &PortRef) -> Result<(), GraphError> {
        let before = self.wires.len();
        self.wires.retain(|w| !(&w.from == from && &w.to == to));
        if self.wires.len() == before {
            return err(format!("there is no wire from {from} to {to}"));
        }
        Ok(())
    }

    /// Publishes output port `from` as `name`. Returns the output's id.
    pub fn publish(
        &mut self,
        reg: &Registry,
        name: &str,
        kind: OutputKind,
        from: PortRef,
    ) -> Result<u32, GraphError> {
        let name = name.trim();
        if name.is_empty() || name.contains('\\') || name.contains('`') {
            return err(format!(
                "'{name}' cannot name an output: it must not be empty or hold \\ or `"
            ));
        }
        if self.output(name).is_some() {
            return err(format!("an output is already named '{name}'"));
        }
        let n = self
            .node(from.node)
            .ok_or_else(|| GraphError(format!("there is no node {}", from.node)))?;
        let def = reg
            .of(n)
            .ok_or_else(|| GraphError("a missing node cannot be published".into()))?;
        let Some(port) = def.output(&from.port) else {
            return err(format!(
                "node {} ({}) has no output '{}'",
                from.node, n.ty, from.port
            ));
        };
        let wanted = match kind {
            OutputKind::Number => crate::value::ValueType::Number,
            OutputKind::Point => crate::value::ValueType::Point,
        };
        if !can_convert(port.ty, wanted) {
            return err(format!(
                "{from} gives {}, which cannot be published as a {}",
                port.ty.name(),
                wanted.name()
            ));
        }
        let id = self.next()?;
        self.outputs.push(Published {
            id,
            name: name.to_owned(),
            kind,
            from,
        });
        Ok(id)
    }

    /// Takes the output named `name` out of the published ones.
    pub fn unpublish(&mut self, name: &str) -> Result<(), GraphError> {
        let before = self.outputs.len();
        self.outputs.retain(|o| o.name != name);
        if self.outputs.len() == before {
            return err(format!("no output is named '{name}'"));
        }
        Ok(())
    }
}
