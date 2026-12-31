// SPDX-License-Identifier: AGPL-3.0-or-later
//! Applying an edit to a graph (docs/design/artisan-core.md §6). What the
//! settings of a block may name depends on where the graph lives: in a part
//! ([`InPart`]) or in a document of its own (`design_loop`). That is its
//! [`Host`]; the rest is the same for both.

use crate::artisan::{parameter_in, registry, ArtisanEdit, Fragment, PARAMETER, REFERENCE};
use crate::artisan_dimension::DIMENSION;
use crate::doc::{Document, FeatureId, Reference};
use crate::params::expr;
use kangal_artisan::{GraphDoc, GraphError, NodeId, PortRef, Registry, Value};
use std::collections::BTreeMap;

/// Where a graph lives.
pub trait Host {
    /// The blocks it may have.
    fn registry(&self) -> &Registry;

    /// Gives a block a setting; names are kept by reference.
    fn set_option(
        &self,
        g: &mut GraphDoc,
        node: NodeId,
        name: &str,
        value: &Value,
    ) -> Result<Option<u32>, String>;

    /// Makes a block read geometry of the part.
    fn set_reference(
        &self,
        _g: &mut GraphDoc,
        node: NodeId,
        _reference: &Reference,
    ) -> Result<Option<u32>, String> {
        Err(format!("node {node} is no part geometry node"))
    }

    /// Why it has no clusters, if it has none.
    fn clusters(&self) -> Result<(), String> {
        Ok(())
    }
}

/// The graph of the Artisan feature `me` of a part.
struct InPart<'a> {
    doc: &'a Document,
    me: FeatureId,
}

fn done(r: Result<(), GraphError>) -> Result<Option<u32>, String> {
    r.map(|_| None).map_err(|e| e.0)
}

impl Host for InPart<'_> {
    fn registry(&self) -> &Registry {
        registry()
    }

    fn set_option(
        &self,
        g: &mut GraphDoc,
        node: NodeId,
        name: &str,
        value: &Value,
    ) -> Result<Option<u32>, String> {
        let ty = g.graph.node(node).map_or("", |n| n.ty.as_str());
        match name {
            "reference" if ty == REFERENCE => {
                let text = value.to_string();
                let r = crate::artisan_part::parse_reference(self.doc, &text)
                    .ok_or_else(|| format!("nothing of the part is called '{text}'"))?;
                self.set_reference(g, node, &r)
            }
            "parameter" if ty == PARAMETER || ty == DIMENSION => {
                let stored = self.parameter(g, node, &value.to_string())?;
                done(g.graph.set_option(registry(), node, name, stored))
            }
            _ => done(g.graph.set_option(registry(), node, name, value.clone())),
        }
    }

    fn set_reference(
        &self,
        g: &mut GraphDoc,
        node: NodeId,
        reference: &Reference,
    ) -> Result<Option<u32>, String> {
        if g.graph.node(node).is_some_and(|n| n.ty != REFERENCE) {
            return Err(format!("node {node} is no part geometry node"));
        }
        set_reference(self.doc, self.me, g, node, reference)
    }
}

impl InPart<'_> {
    /// The parameter called `text`, for block `node`, as it is kept.
    fn parameter(&self, g: &GraphDoc, node: NodeId, text: &str) -> Result<Value, String> {
        let InPart { doc, me } = *self;
        let r = doc
            .resolve_param(text)
            .or_else(|| parameter_in(text).filter(|r| doc.param_value(r).is_some()))
            .ok_or_else(|| format!("no parameter of the part is called '{text}'"))?;
        if r.feature_id() == Some(me) {
            return Err("a graph cannot read its own outputs".into());
        }
        let reads = g
            .graph
            .node(node)
            .is_some_and(|n| crate::artisan_dimension::reads_parameter(&g.graph, n));
        if let Some(f) = r.feature_id().filter(|_| reads) {
            if doc.is_downstream(f, me) {
                return Err(format!(
                    "{} is updated after this graph: reading it would make a cycle",
                    doc.param_label(&r)
                ));
            }
        }
        Ok(Value::Text(expr::stored_ref(&r)))
    }
}

impl ArtisanEdit {
    /// Applies the edit to the graph of feature `me` in `doc`. Returns the
    /// id of a node or output it made.
    pub fn apply(
        &self,
        doc: &Document,
        me: FeatureId,
        g: &mut GraphDoc,
    ) -> Result<Option<u32>, String> {
        self.apply_in(&InPart { doc, me }, g)
    }

    /// Applies the edit to a graph that lives in `host`. What would put
    /// something off the canvas is refused.
    pub fn apply_in(&self, host: &dyn Host, g: &mut GraphDoc) -> Result<Option<u32>, String> {
        let made = self.done_in(host, g)?;
        match g.layout.is_off_canvas() {
            true => Err(kangal_artisan::place::OFF_CANVAS.to_owned()),
            false => Ok(made),
        }
    }

    fn done_in(&self, host: &dyn Host, g: &mut GraphDoc) -> Result<Option<u32>, String> {
        let reg = host.registry();
        let e = |r: Result<(), kangal_artisan::GraphError>| r.map(|_| None).map_err(|e| e.0);
        let node_exists = |g: &GraphDoc, node: NodeId| {
            g.graph
                .node(node)
                .map(|_| ())
                .ok_or_else(|| format!("there is no node {node}"))
        };
        match self {
            ArtisanEdit::AddNode { ty, at } => {
                let id = g.graph.add_node(reg, ty).map_err(|e| e.0)?;
                if let Some(at) = at {
                    g.layout.positions.insert(id, *at);
                }
                Ok(Some(id.0))
            }
            ArtisanEdit::RemoveNode { node } => {
                g.graph.remove_node(*node).map_err(|e| e.0)?;
                g.tidy_layout();
                Ok(None)
            }
            ArtisanEdit::SetConstant { node, port, values } => {
                e(g.graph.set_constant(reg, *node, port, values.clone()))
            }
            ArtisanEdit::SetReference { node, reference } => {
                node_exists(g, *node)?;
                host.set_reference(g, *node, reference)
            }
            ArtisanEdit::SetOption { node, name, value } => host.set_option(g, *node, name, value),
            ArtisanEdit::SetFlags { node, port, flags } => {
                node_exists(g, *node)?;
                let n = g.graph.node_mut(*node).expect("checked");
                if let Some(def) = reg.of(n) {
                    if def.input(port).is_none() {
                        return Err(format!("node {node} has no input '{port}'"));
                    }
                }
                if flags.is_empty() {
                    n.flags.remove(port);
                } else {
                    n.flags.insert(port.clone(), *flags);
                }
                Ok(None)
            }
            ArtisanEdit::SetMatching {
                node,
                matching,
                by_order,
            } => {
                node_exists(g, *node)?;
                let n = g.graph.node_mut(*node).expect("checked");
                n.matching = *matching;
                n.by_order = *by_order;
                Ok(None)
            }
            ArtisanEdit::Connect { from, to } => e(g.graph.connect(reg, from.clone(), to.clone())),
            ArtisanEdit::Disconnect { from, to } => e(g.graph.disconnect(from, to)),
            ArtisanEdit::Publish { name, kind, from } => g
                .graph
                .publish(reg, name, *kind, from.clone())
                .map(Some)
                .map_err(|e| e.0),
            ArtisanEdit::Unpublish { name } => e(g.graph.unpublish(name)),
            ArtisanEdit::Move { node, at } => {
                node_exists(g, *node)?;
                g.layout.positions.insert(*node, *at);
                Ok(None)
            }
            ArtisanEdit::Layout { change } => change.apply(g).map(|_| None),
            ArtisanEdit::Cluster { change } => {
                host.clusters()?;
                change.apply(host, g)
            }
            ArtisanEdit::Catalogue { node, change } => {
                change.apply_to(reg, &mut g.graph, *node).map(|_| None)
            }
            ArtisanEdit::Paste { fragment, offset } => paste(host, g, fragment, *offset),
        }
    }
}

/// Adds the fragment's nodes with their settings, values and inner wires.
/// Options go through [`ArtisanEdit::SetOption`], so a pasted part
/// parameter or part geometry node is checked as if it were set by hand
/// (no reading of the graph itself or of a later feature).
fn paste(
    host: &dyn Host,
    g: &mut GraphDoc,
    f: &Fragment,
    offset: [f32; 2],
) -> Result<Option<u32>, String> {
    if f.nodes.is_empty() {
        return Err("there is nothing to paste".into());
    }
    let reg = host.registry();
    let mut map: BTreeMap<NodeId, NodeId> = BTreeMap::new();
    let mut first = None;
    for n in &f.nodes {
        if map.contains_key(&n.id) {
            return Err(format!("node {} is in the copy twice", n.id));
        }
        let id = g.graph.add_node(reg, &n.ty).map_err(|e| e.0)?;
        first.get_or_insert(id.0);
        map.insert(n.id, id);
        // The settings first: they may say what ports the block has.
        // Those every block of its type has go before those they give it.
        let is_usual = |name: &str| {
            let def = reg.get(&n.ty);
            def.is_some_and(|d| d.options.iter().any(|o| o.name == name))
        };
        let (usual, own): (Vec<_>, Vec<_>) = n.options.iter().partition(|o| is_usual(o.0));
        for (name, value) in usual.into_iter().chain(own) {
            ArtisanEdit::SetOption {
                node: id,
                name: name.clone(),
                value: value.clone(),
            }
            .apply_in(host, g)?;
        }
        for (port, values) in &n.constants {
            g.graph
                .set_constant(reg, id, port, values.clone())
                .map_err(|e| e.0)?;
        }
        let new = g.graph.node_mut(id).expect("just added");
        new.flags = n.flags.clone();
        new.matching = n.matching;
        new.by_order = n.by_order;
        if let Some(name) = f.names.get(&n.id) {
            g.layout.names.insert(id, name.clone());
        }
        if let Some(at) = f.positions.get(&n.id) {
            g.layout
                .positions
                .insert(id, [at[0] + offset[0], at[1] + offset[1]]);
        }
    }
    for w in &f.wires {
        let (Some(a), Some(b)) = (map.get(&w.from.node), map.get(&w.to.node)) else {
            return Err("a copied wire runs to a node outside the copy".into());
        };
        let from = PortRef::new(*a, &w.from.port);
        let to = PortRef::new(*b, &w.to.port);
        g.graph.connect(reg, from, to).map_err(|e| e.0)?;
    }
    for group in &f.groups {
        let mut group = group.clone();
        group.nodes = group
            .nodes
            .iter()
            .filter_map(|n| map.get(n).copied())
            .collect();
        g.layout.groups.push(group);
    }
    Ok(first)
}

/// Makes `node` read `r`, unless that would read the graph itself or a
/// feature updated after it.
fn set_reference(
    doc: &Document,
    me: FeatureId,
    g: &mut GraphDoc,
    node: NodeId,
    r: &crate::doc::Reference,
) -> Result<Option<u32>, String> {
    let features = r.features();
    if features.is_empty() && !matches!(r, crate::doc::Reference::Frame(_)) {
        return Err("the reference names nothing of the part".into());
    }
    for f in features {
        let name = doc
            .feature(f)
            .map(|x| x.name.clone())
            .ok_or_else(|| format!("feature {} is not in the part", f.0))?;
        if f == me {
            return Err("a graph cannot read its own result".into());
        }
        if doc.is_downstream(f, me) {
            return Err(format!(
                "{name} is updated after this graph: reading it would make a cycle"
            ));
        }
    }
    g.graph
        .set_option(
            registry(),
            node,
            "reference",
            crate::artisan_part::stored(r),
        )
        .map(|_| None)
        .map_err(|e| e.0)
}
