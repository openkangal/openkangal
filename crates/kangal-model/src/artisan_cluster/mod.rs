// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clusters (docs/design/artisan-core.md §19): several blocks of a graph as
//! one. The blocks are kept in an option of the cluster's node, so they are
//! saved with the part, copied with the node, and pasted into other graphs.
//! Its ports ([`ports`]) and settings are those its [`Definition`] names.
//! Before a run every cluster is replaced by its blocks ([`put`]).

mod edit;
mod make;
mod offer;
mod ports;
mod put;
#[cfg(test)]
mod tests;

pub use edit::ClusterEdit;
pub use offer::Offered;
pub(crate) use ports::{cluster_node, shape, PASSES};
pub(crate) use put::expanded;
pub use put::places;

use crate::artisan::{Fragment, DIMENSION, OUTPUT, PARAMETER, REFERENCE, TEXTURE};
use crate::kept::Kept;
use kangal_artisan::graph::{Layout, Note};
use kangal_artisan::hash::Fnv;
use kangal_artisan::{Graph, GraphDoc, Node, NodeId, PortRef, Value};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The node type of a cluster.
pub const CLUSTER: &str = "graph.cluster@1";
/// The option that keeps the blocks.
pub const DEFINITION: &str = "definition";
/// The longest name of a port or setting, in characters.
const MAX_NAME: usize = 60;
/// The most ports of a side, and settings, of a cluster.
const MAX_PORTS: usize = 200;

/// A port of a cluster: the port of a block in it that it stands for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outlet {
    pub name: String,
    pub port: PortRef,
}

/// What of a block in a cluster is set from outside.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Inner {
    /// A setting of it: the family of a standard part, the item chosen.
    Option(String),
    /// The value typed at an input of it: that of a slider.
    Input(String),
}

/// A setting on the outside of a cluster. Its value is a setting of the
/// cluster's node; without one the blocks keep their own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    pub name: String,
    pub node: NodeId,
    pub of: Inner,
}

/// The block of a library a cluster follows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub id: String,
    pub version: u32,
    /// [`Definition::stamp`] as it was taken from the library.
    pub stamp: String,
}

/// What is in a cluster.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Definition {
    pub blocks: Fragment,
    #[serde(default)]
    pub inputs: Vec<Outlet>,
    #[serde(default)]
    pub outputs: Vec<Outlet>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<Setting>,
    /// Texts on the canvas inside.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<Link>,
}

/// Blocks that read or write the part stay beside a cluster, so that it can
/// go to any part.
pub fn stays_outside(ty: &str) -> bool {
    [DIMENSION, OUTPUT, PARAMETER, REFERENCE, TEXTURE].contains(&ty)
}

static LAST: Kept<Definition> = Kept::new(64);

impl Definition {
    /// What `n` keeps, if it is a cluster that can be read.
    pub fn of(n: &Node) -> Option<Arc<Definition>> {
        match n.options.get(DEFINITION) {
            Some(Value::Text(t)) if n.ty == CLUSTER => LAST.get(t, read).ok(),
            _ => None,
        }
    }

    /// As the option of a cluster keeps it.
    pub fn written(&self) -> Value {
        Value::Text(serde_json::to_string(self).expect("a cluster is plain data"))
    }

    /// Tells one content from another, whatever library it comes from.
    pub fn stamp(&self) -> String {
        let own = Definition {
            link: None,
            ..self.clone()
        };
        let mut h = Fnv::new();
        h.str(&own.written().to_string());
        format!("{:016x}", h.finish())
    }

    /// Was it changed since it was taken from the library?
    pub fn is_changed(&self) -> bool {
        self.link.as_ref().is_some_and(|l| l.stamp != self.stamp())
    }

    /// The block inside with this id.
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.blocks.nodes.iter().find(|n| n.id == id)
    }

    /// The blocks as a graph of their own, to look into and to edit.
    pub fn graph(&self) -> GraphDoc {
        let Fragment {
            nodes,
            wires,
            positions,
            groups,
            names,
        } = self.blocks.clone();
        GraphDoc {
            graph: Graph {
                nodes,
                wires,
                ..Graph::default()
            },
            layout: Layout {
                positions,
                groups,
                names,
                notes: self.notes.clone(),
                ..Layout::default()
            },
        }
    }

    /// Why it cannot be used, in words.
    fn check(&self) -> Result<(), String> {
        let settings = self.settings.iter().map(|s| &s.name);
        let ports = |l: &[Outlet]| l.iter().map(|o| o.name.clone()).collect::<Vec<_>>();
        let lists = [
            ("input", ports(&self.inputs)),
            ("output", ports(&self.outputs)),
            ("setting", settings.cloned().collect()),
        ];
        for (what, names) in lists {
            if names.len() > MAX_PORTS {
                return Err(format!("a cluster has at most {MAX_PORTS} {what}s"));
            }
            for (i, name) in names.iter().enumerate() {
                let length = name.trim().chars().count();
                if length == 0 || length > MAX_NAME {
                    return Err(format!(
                        "the name of an {what} has 1 to {MAX_NAME} characters"
                    ));
                }
                if names[..i].contains(name) {
                    return Err(format!("two {what}s are called '{name}'"));
                }
                if what == "setting" && [DEFINITION, PASSES].contains(&name.as_str()) {
                    return Err(format!("a setting cannot be called '{name}'"));
                }
            }
        }
        let own = |p: &PortRef| self.node(p.node).is_some();
        let has_all = (self.inputs.iter().chain(&self.outputs)).all(|o| own(&o.port))
            && self.settings.iter().all(|s| self.node(s.node).is_some());
        match has_all {
            true => Ok(()),
            false => Err("a port or setting belongs to a block that is not in the cluster".into()),
        }
    }
}

fn read(text: &str) -> Result<Definition, String> {
    serde_json::from_str(text).map_err(|e| format!("the cluster is damaged: {e}"))
}

/// The cluster `id` of `g`.
fn definition(g: &Graph, id: NodeId) -> Result<Arc<Definition>, String> {
    let found = g.node(id).and_then(Definition::of);
    found.ok_or_else(|| format!("node {id} is no cluster"))
}

/// The blocks inside the clusters `path`, each within the one before, as a
/// graph; for an empty path `g` itself.
pub fn inside(g: &GraphDoc, path: &[NodeId]) -> Option<GraphDoc> {
    let mut found = g.clone();
    for id in path {
        found = found.graph.node(*id).and_then(Definition::of)?.graph();
    }
    Some(found)
}

/// The block a setting of the cluster `n` belongs to, with the settings made
/// outside, and what of it is set.
pub fn set_from_outside(n: &Node, setting: &str) -> Option<(Node, Inner)> {
    let d = Definition::of(n)?;
    let of = |name: &str| d.settings.iter().find(|s| s.name == name);
    let own = of(setting)?;
    let mut inner = d.node(own.node)?.clone();
    for s in d.settings.iter().filter(|s| s.node == own.node) {
        if let Some(v) = n.options.get(&s.name) {
            put::give(&mut inner, &s.of, v.clone());
        }
    }
    Some((inner, own.of.clone()))
}
