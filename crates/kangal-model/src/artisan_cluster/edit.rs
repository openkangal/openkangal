// SPDX-License-Identifier: AGPL-3.0-or-later
//! Changes of clusters: made and opened, their outside chosen, their blocks
//! changed where they lie, and one taken from a library again.

use super::{definition, make, ports, put, stays_outside, Definition, Outlet, Setting, DEFINITION};
use crate::artisan::{ArtisanEdit, Fragment};
use crate::artisan_host::Host;
use kangal_artisan::{GraphDoc, NodeId, OutputKind, PortRef, Published};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A change that makes, opens or alters a cluster.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum ClusterEdit {
    /// Puts blocks into one, named `name`; the wires that ran into them and
    /// out of them become its inputs and outputs.
    Make { nodes: Vec<NodeId>, name: String },
    /// Puts the blocks of a cluster back into the graph.
    Open { node: NodeId },
    /// What the closed cluster shows: its ports and settings, in their
    /// order. Wires and values follow a new name.
    Outside {
        node: NodeId,
        inputs: Vec<Outlet>,
        outputs: Vec<Outlet>,
        #[serde(default)]
        settings: Vec<Setting>,
    },
    /// Changes the blocks inside.
    Inside {
        node: NodeId,
        change: Box<ArtisanEdit>,
    },
    /// Takes the content of `definition` (the block of a library as it is
    /// now); wires, values and settings of the same names stay.
    Replace {
        node: NodeId,
        definition: Box<Definition>,
    },
    /// Follows its library no longer.
    Unlink { node: NodeId },
}

impl ArtisanEdit {
    /// The same change of the blocks inside the clusters `path`, each within
    /// the one before.
    pub fn within(self, path: &[NodeId]) -> ArtisanEdit {
        path.iter().rev().fold(self, |change, node| {
            let (node, change) = (*node, Box::new(change));
            let change = ClusterEdit::Inside { node, change };
            ArtisanEdit::Cluster { change }
        })
    }
}

impl ClusterEdit {
    /// Applies the edit to a graph of `host`; gives the id of the cluster or
    /// block made.
    pub(crate) fn apply(&self, host: &dyn Host, g: &mut GraphDoc) -> Result<Option<u32>, String> {
        match self {
            ClusterEdit::Make { nodes, name } => {
                return make::make(g, nodes, name).map(|n| Some(n.0));
            }
            ClusterEdit::Open { node } => put::open(g, *node)?,
            ClusterEdit::Outside {
                node,
                inputs,
                outputs,
                settings,
            } => {
                let old = definition(&g.graph, *node)?;
                let new = Definition {
                    inputs: inputs.clone(),
                    outputs: outputs.clone(),
                    settings: settings.clone(),
                    ..(*old).clone()
                };
                outside(g, *node, &old, new)?;
            }
            ClusterEdit::Inside { node, change } => return inside(host, g, *node, change),
            ClusterEdit::Replace {
                node,
                definition: new,
            } => {
                definition(&g.graph, *node)?;
                new.check()?;
                keep(g, *node, new)?;
            }
            ClusterEdit::Unlink { node } => {
                let mut d = (*definition(&g.graph, *node)?).clone();
                d.link = None;
                keep(g, *node, &d)?;
            }
        }
        Ok(None)
    }
}

/// Gives cluster `id` the content `d`. Settings `d` does not have are gone.
fn keep(g: &mut GraphDoc, id: NodeId, d: &Definition) -> Result<(), String> {
    let n = g.graph.node_mut(id).ok_or("there is no such cluster")?;
    (n.options).retain(|name, _| d.settings.iter().any(|s| s.name == *name));
    n.options.insert(DEFINITION.into(), d.written());
    Ok(())
}

/// The new name of each port of `old` that `new` still has.
fn followed(old: &[Outlet], new: &[Outlet]) -> BTreeMap<String, String> {
    let of = |o: &Outlet| {
        let now = new.iter().find(|n| n.port == o.port)?;
        Some((o.name.clone(), now.name.clone()))
    };
    old.iter().filter_map(of).collect()
}

/// `map` with its keys renamed by `names`; what has no new name is gone.
fn renamed<T>(map: &mut BTreeMap<String, T>, names: &BTreeMap<String, String>) {
    let all = std::mem::take(map).into_iter();
    map.extend(all.filter_map(|(k, v)| Some((names.get(&k)?.clone(), v))));
}

/// Is what `d` shows outside there to be shown?
fn check(d: &Definition) -> Result<(), String> {
    d.check()?;
    let gone = |name: &str| Err(format!("no block in the cluster has what '{name}' shows"));
    let reg = crate::artisan::registry();
    let has = |o: &Outlet, is_input: bool| {
        let def = d.node(o.port.node).and_then(|n| reg.of(n));
        // A type of a plugin that is not here is left as it is.
        def.is_none_or(|def| match is_input {
            true => def.input(&o.port.port).is_some(),
            false => def.output(&o.port.port).is_some(),
        })
    };
    if let Some(o) = d.inputs.iter().find(|o| !has(o, true)) {
        return gone(&o.name);
    }
    if let Some(o) = d.outputs.iter().find(|o| !has(o, false)) {
        return gone(&o.name);
    }
    match d.settings.iter().find(|s| ports::setting(d, s).is_none()) {
        Some(s) => Err(format!(
            "'{}' cannot be set outside: give it a value inside first",
            s.name
        )),
        None => Ok(()),
    }
}

/// Shows the ports and settings of `new` at the cluster `id`; the wires of a
/// port taken away go with it.
fn outside(g: &mut GraphDoc, id: NodeId, old: &Definition, new: Definition) -> Result<(), String> {
    check(&new)?;
    let inputs = followed(&old.inputs, &new.inputs);
    let outputs = followed(&old.outputs, &new.outputs);
    let is_gone = |o: &&Published| o.from.node == id && !outputs.contains_key(&o.from.port);
    if let Some(o) = g.graph.outputs.iter().find(is_gone) {
        return Err(format!("the published output '{}' comes from it", o.name));
    }
    let name = |p: &mut PortRef, names: &BTreeMap<String, String>| match names.get(&p.port) {
        _ if p.node != id => true,
        Some(new) => {
            p.port.clone_from(new);
            true
        }
        None => false,
    };
    (g.graph.wires).retain_mut(|w| name(&mut w.from, &outputs) && name(&mut w.to, &inputs));
    for o in &mut g.graph.outputs {
        name(&mut o.from, &outputs);
    }
    let settings = |s: &Setting| {
        let now = new
            .settings
            .iter()
            .find(|n| (n.node, &n.of) == (s.node, &s.of))?;
        Some((s.name.clone(), now.name.clone()))
    };
    let settings: BTreeMap<String, String> = old.settings.iter().filter_map(settings).collect();
    let n = g.graph.node_mut(id).ok_or("there is no such cluster")?;
    renamed(&mut n.constants, &inputs);
    renamed(&mut n.flags, &inputs);
    renamed(&mut n.options, &settings);
    keep(g, id, &new)
}

/// Applies `change` to the blocks in the cluster `id`.
fn inside(
    host: &dyn Host,
    g: &mut GraphDoc,
    id: NodeId,
    change: &ArtisanEdit,
) -> Result<Option<u32>, String> {
    if matches!(
        change,
        ArtisanEdit::Publish { .. } | ArtisanEdit::Unpublish { .. }
    ) {
        return Err(
            "a cluster publishes nothing itself: give it an output and publish that".into(),
        );
    }
    let old = definition(&g.graph, id)?;
    let mut own = old.graph();
    // As published outputs the outlets follow a block that is renamed or gone.
    let ports = old.outputs.iter().enumerate();
    own.graph.outputs = ports
        .map(|(k, o)| Published {
            id: k as u32,
            name: o.name.clone(),
            kind: OutputKind::Number,
            from: o.port.clone(),
        })
        .collect();
    let made = change.apply_in(host, &mut own)?;
    if own.graph.nodes.iter().any(|n| stays_outside(&n.ty)) {
        return Err(
            "a block that reads or writes the part stays outside a cluster: give the cluster an input or output for it"
                .into(),
        );
    }
    if own.graph.nodes.is_empty() {
        return Err("a cluster needs a block".into());
    }
    let mut new = Definition {
        outputs: (own.graph.outputs.iter())
            .map(|o| Outlet {
                name: o.name.clone(),
                port: o.from.clone(),
            })
            .collect(),
        notes: own.layout.notes.clone(),
        blocks: Fragment::whole(&own),
        ..(*old).clone()
    };
    new.forget_what_is_gone();
    keep(g, id, &new)?;
    Ok(made)
}

impl Definition {
    /// Drops the ports and settings whose blocks, or whose ports of them, are
    /// no longer there. Wires at them stay, and show what was lost.
    fn forget_what_is_gone(&mut self) {
        let reg = crate::artisan::registry();
        let blocks = &self.blocks;
        let of = |id: NodeId| blocks.nodes.iter().find(|n| n.id == id);
        let has = |o: &Outlet, input: bool| {
            of(o.port.node).is_some_and(|n| {
                reg.of(n).is_none_or(|def| match input {
                    true => def.input(&o.port.port).is_some(),
                    false => def.output(&o.port.port).is_some(),
                })
            })
        };
        self.inputs.retain(|o| has(o, true));
        self.outputs.retain(|o| has(o, false));
        let shown = self.clone();
        let is_there = |s: &Setting| ports::setting(&shown, s).is_some();
        self.settings.retain(is_there);
    }
}
