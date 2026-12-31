// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks of the library in a graph: placed, compared with what the library
//! has now, and brought up to it when a user says so. A part keeps what it
//! was built with, so it opens the same without the library.

use super::Library;
use crate::artisan::{ArtisanEdit, Fragment};
use crate::artisan_cluster::{ClusterEdit, Definition, DEFINITION};
use crate::session::Session;
use kangal_artisan::Node;

/// How a linked cluster stands to its library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linked {
    /// The version it has.
    pub version: u32,
    /// The library has another content now: that version.
    pub other: Option<u32>,
    /// It was changed in this graph.
    pub changed_here: bool,
    /// The library was read and does not have it.
    pub is_gone: bool,
}

impl Linked {
    /// How the cluster `node` stands to `library`; none: it follows none.
    pub fn of(node: &Node, library: &Library) -> Option<Linked> {
        let d = Definition::of(node)?;
        let link = d.link.as_ref()?;
        let there = library.get(&link.id);
        let own = d.stamp();
        // The same content by another way is the same block.
        let is_same = there.is_some_and(|b| b.stamp == own);
        Some(Linked {
            version: match there {
                Some(b) if is_same => b.about.version,
                _ => link.version,
            },
            other: there
                .filter(|b| !is_same && b.stamp != link.stamp)
                .map(|b| b.about.version),
            changed_here: !is_same && own != link.stamp,
            is_gone: library.is_read() && there.is_none(),
        })
    }
}

impl Session {
    /// The block `id_or_name` of the library, to be pasted: a copy, or
    /// `linked` to it.
    pub fn library_fragment(&self, id_or_name: &str, linked: bool) -> Result<Fragment, String> {
        let library = self.block_library();
        let found = library.find(id_or_name);
        let block = found.ok_or_else(|| format!("the library has no block '{id_or_name}'"))?;
        let mut out = block.blocks.clone();
        if linked {
            let d = block.cluster.as_ref();
            let d = d.ok_or("only a cluster can be linked: this block is placed as a copy")?;
            let own = Definition {
                link: Some(block.link()),
                ..(**d).clone()
            };
            out.nodes[0]
                .options
                .insert(DEFINITION.into(), own.written());
        }
        if let [one] = out.nodes.as_slice() {
            let name = &block.about.name;
            out.names.entry(one.id).or_insert_with(|| name.clone());
        }
        Ok(out)
    }

    /// The edit that brings the linked cluster `node` to what the library has
    /// now. Wires, values and settings of the same names stay.
    pub fn library_update(&self, node: &Node) -> Result<ArtisanEdit, String> {
        let link = Definition::of(node).and_then(|d| d.link.clone());
        let link = link.ok_or("the block follows no library")?;
        let block = self.block_library().get(&link.id);
        let block = block.ok_or("the library does not have it any more")?;
        let d = block.cluster.as_ref();
        let d = d.ok_or("in the library it is no cluster any more")?;
        let definition = Definition {
            link: Some(block.link()),
            ..(**d).clone()
        };
        Ok(ArtisanEdit::Cluster {
            change: ClusterEdit::Replace {
                node: node.id,
                definition: Box::new(definition),
            },
        })
    }
}
