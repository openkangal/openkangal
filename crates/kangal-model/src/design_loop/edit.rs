// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edits of a design graph: those of any graph of blocks, and feedback
//! wires.

use super::{OF, RESULT, STUDY, STUDY_BLOCK, VALUE};
use crate::artisan::ArtisanEdit;
use crate::artisan_host::Host;
use crate::item::edit::rename_port;
use kangal_artisan::{GraphDoc, NodeId, PortRef, Registry, Value};
use kangal_loop::{Blocks, ConnectError, DesignGraph, FOLLOW, SEARCH, VARIABLE};
use serde::{Deserialize, Serialize};

/// One change of the graph.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum LoopEdit {
    Blocks {
        change: ArtisanEdit,
    },
    /// A wire that carries the value of the round before; `start` is what
    /// the first round has.
    ConnectBack {
        from: PortRef,
        to: PortRef,
        start: Vec<Value>,
    },
    DisconnectBack {
        to: PortRef,
    },
}

/// Finds what a user names in the documents of the graph; an error says why
/// there is no such thing.
pub trait Names {
    /// A dimension of a design as a block keeps it.
    fn dimension(&self, text: &str) -> Result<String, String>;
    /// A value the design gives, such as a cost, as a block keeps it.
    fn value(&self, text: &str) -> Result<String, String>;
    /// A study as a block keeps it.
    fn study(&self, text: &str) -> Result<String, String>;
}

struct InLoop<'a> {
    names: &'a dyn Names,
    blocks: &'a Blocks,
}

impl Host for InLoop<'_> {
    fn registry(&self) -> &Registry {
        self.blocks.registry()
    }

    fn set_option(
        &self,
        g: &mut GraphDoc,
        node: NodeId,
        name: &str,
        value: &Value,
    ) -> Result<Option<u32>, String> {
        let ty = g.graph.node(node).map_or("", |n| n.ty.as_str());
        let kept = match (ty, name) {
            (VARIABLE, "of") => Value::Text(self.names.dimension(&value.to_string())?),
            (VALUE, OF) => Value::Text(self.names.value(&value.to_string())?),
            (ty, STUDY) if ty == RESULT || ty.starts_with(STUDY_BLOCK) => {
                Value::Text(self.names.study(&value.to_string())?)
            }
            _ => value.clone(),
        };
        let set = g.graph.set_option(self.registry(), node, name, kept);
        set.map(|()| None).map_err(|e| e.0)
    }

    fn clusters(&self) -> Result<(), String> {
        Err("a design graph has no clusters: use a group".into())
    }
}

impl LoopEdit {
    /// Applies the edit; a refused one leaves the graph as it was. Returns
    /// the id of a block it made.
    pub fn apply(
        &self,
        names: &dyn Names,
        blocks: &Blocks,
        graph: &mut DesignGraph,
    ) -> Result<Option<u32>, String> {
        let mut next = graph.clone();
        let made = match self {
            LoopEdit::Blocks { change } => change_blocks(change, names, blocks, &mut next)?,
            LoopEdit::ConnectBack { from, to, start } => {
                let done = next.connect_back(blocks, from.clone(), to.clone(), start.clone());
                done.map(|()| None).map_err(|e| e.0)?
            }
            LoopEdit::DisconnectBack { to } => {
                next.disconnect_back(to).map(|_| None).map_err(|e| e.0)?
            }
        };
        *graph = next;
        Ok(made)
    }
}

fn change_blocks(
    change: &ArtisanEdit,
    names: &dyn Names,
    blocks: &Blocks,
    graph: &mut DesignGraph,
) -> Result<Option<u32>, String> {
    match change {
        ArtisanEdit::Connect { from, to } => {
            let done = graph.connect(blocks, from.clone(), to.clone());
            return done.map(|()| None).map_err(|e| e.to_string());
        }
        ArtisanEdit::RemoveNode { node } => {
            return graph.remove_node(*node).map(|()| None).map_err(|e| e.0);
        }
        ArtisanEdit::Catalogue { node, change } => {
            let own = &mut graph.blocks.graph;
            let renamed = change.apply_to(blocks.registry(), own, *node)?;
            // Feedback wires stay on a renamed column as others do.
            for f in graph.feedback.iter_mut().filter(|f| f.from.node == *node) {
                if let Some(renamed) = &renamed {
                    rename_port(&mut f.from.port, renamed);
                }
            }
            return Ok(None);
        }
        _ => {}
    }
    let made = change.apply_in(&InLoop { names, blocks }, &mut graph.blocks)?;
    // A new search follows with its meshes; one from before that was there does not.
    if let (ArtisanEdit::AddNode { ty, .. }, Some(id)) = (change, made) {
        if ty == SEARCH {
            let node = graph.blocks.graph.nodes.iter_mut().find(|n| n.id.0 == id);
            if let Some(node) = node {
                node.options.insert(FOLLOW.to_owned(), Value::Bool(true));
            }
        }
    }
    // Pasted blocks bring wires, which may close a circle through the design.
    match graph.circle(blocks) {
        Some(c) => Err(ConnectError::Circle(c).to_string()),
        None => Ok(made),
    }
}
