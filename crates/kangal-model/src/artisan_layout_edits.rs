// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edits of what the Artisan canvas shows beside the graph itself
//! (docs/design/artisan-core.md §16): names of blocks, groups with a title
//! and a colour, notes, and which blocks show their geometry in the 3D
//! view. They change the layout layer only, never what a graph gives.

use kangal_artisan::graph::{Group, Note};
use kangal_artisan::{GraphDoc, NodeId};
use serde::{Deserialize, Serialize};

/// One change of the layout layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum LayoutEdit {
    /// Names a block; an empty name gives its type's title back.
    Name { node: NodeId, name: String },
    /// Puts blocks into a group of their own (out of the groups they were
    /// in).
    Group {
        name: String,
        nodes: Vec<NodeId>,
        #[serde(default)]
        colour: Option<[u8; 3]>,
    },
    /// Changes the title and colour of group `index`.
    SetGroup {
        index: usize,
        name: String,
        #[serde(default)]
        colour: Option<[u8; 3]>,
    },
    /// Takes group `index` away; its blocks stay.
    Ungroup { index: usize },
    /// Writes a note on the canvas.
    AddNote { text: String, at: [f32; 2] },
    /// Changes note `index`; an empty text takes it away.
    SetNote {
        index: usize,
        text: String,
        at: [f32; 2],
    },
    /// Whether a block shows its geometry in the 3D view.
    Preview { node: NodeId, shown: bool },
}

impl LayoutEdit {
    pub fn apply(&self, g: &mut GraphDoc) -> Result<(), String> {
        let known = |g: &GraphDoc, node: &NodeId| match g.graph.node(*node) {
            Some(_) => Ok(()),
            None => Err(format!("there is no node {node}")),
        };
        match self {
            LayoutEdit::Name { node, name } => {
                known(g, node)?;
                let name = name.trim();
                if name.is_empty() {
                    g.layout.names.remove(node);
                } else {
                    g.layout.names.insert(*node, name.to_owned());
                }
            }
            LayoutEdit::Group {
                name,
                nodes,
                colour,
            } => {
                if nodes.is_empty() {
                    return Err("a group needs a block".into());
                }
                nodes.iter().try_for_each(|n| known(g, n))?;
                for other in &mut g.layout.groups {
                    other.nodes.retain(|n| !nodes.contains(n));
                }
                g.layout.groups.retain(|x| !x.nodes.is_empty());
                g.layout.groups.push(Group {
                    name: name.clone(),
                    nodes: nodes.clone(),
                    colour: *colour,
                });
            }
            LayoutEdit::SetGroup {
                index,
                name,
                colour,
            } => {
                let group = g
                    .layout
                    .groups
                    .get_mut(*index)
                    .ok_or_else(|| format!("there is no group {index}"))?;
                group.name = name.clone();
                group.colour = *colour;
            }
            LayoutEdit::Ungroup { index } => {
                if *index >= g.layout.groups.len() {
                    return Err(format!("there is no group {index}"));
                }
                g.layout.groups.remove(*index);
            }
            LayoutEdit::AddNote { text, at } => {
                if text.trim().is_empty() {
                    return Err("the note is empty".into());
                }
                g.layout.notes.push(Note {
                    text: text.clone(),
                    at: *at,
                });
            }
            LayoutEdit::SetNote { index, text, at } => {
                if *index >= g.layout.notes.len() {
                    return Err(format!("there is no note {index}"));
                }
                if text.trim().is_empty() {
                    g.layout.notes.remove(*index);
                } else {
                    g.layout.notes[*index] = Note {
                        text: text.clone(),
                        at: *at,
                    };
                }
            }
            LayoutEdit::Preview { node, shown } => {
                known(g, node)?;
                if *shown {
                    g.layout.hidden.remove(node);
                } else {
                    g.layout.hidden.insert(*node);
                }
            }
        }
        Ok(())
    }
}
