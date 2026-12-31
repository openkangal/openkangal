// SPDX-License-Identifier: AGPL-3.0-or-later
//! The node types a program knows, by id.
//!
//! [`Registry::standard`] holds the pure nodes of this crate. A host adds
//! the nodes that need its document (kangal-core adds the expression and the
//! part parameter) with [`Registry::add`].

use crate::graph::Node;
use crate::node::NodeDef;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Gives a block the ports its own settings ask for (artisan-core.md §3,
/// "Ports of a block's own"): a column of its table, an input its text names.
/// The definition comes with the ports every block of the type has.
pub type ShapeFn = fn(&Node, &mut NodeDef);

#[derive(Clone, Debug, Default)]
pub struct Registry {
    defs: BTreeMap<&'static str, NodeDef>,
    shapes: BTreeMap<&'static str, ShapeFn>,
}

/// Is `id` of the form `<namespace>.<name>@<version>`, all lower case
/// letters, digits and `_`, the version a number from 1?
pub fn valid_id(id: &str) -> bool {
    let Some((name, version)) = id.split_once('@') else {
        return false;
    };
    let Some((ns, short)) = name.split_once('.') else {
        return false;
    };
    let word = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    word(ns) && word(short) && version.parse::<u32>().is_ok_and(|v| v >= 1)
}

impl Registry {
    pub fn new() -> Registry {
        Registry::default()
    }

    /// The pure nodes of this crate.
    pub fn standard() -> Registry {
        let mut r = Registry::new();
        crate::nodes::register(&mut r);
        r
    }

    /// Adds a node type. A second type under the same id is a program
    /// error.
    pub fn add(&mut self, def: NodeDef) {
        assert!(valid_id(def.id), "bad node type id '{}'", def.id);
        let id = def.id;
        let old = self.defs.insert(id, def);
        assert!(old.is_none(), "node type '{id}' added twice");
    }

    /// Adds a node type whose blocks have ports of their own.
    pub fn add_shaped(&mut self, def: NodeDef, shape: ShapeFn) {
        let id = def.id;
        self.add(def);
        self.shapes.insert(id, shape);
    }

    /// The type `id`, for lists and help. The ports of a block that is in a
    /// graph are those of [`Registry::of`].
    pub fn get(&self, id: &str) -> Option<&NodeDef> {
        self.defs.get(id)
    }

    /// The type of `node` with the ports this block has.
    pub fn of(&self, node: &Node) -> Option<Cow<'_, NodeDef>> {
        let def = self.defs.get(node.ty.as_str())?;
        Some(match self.shapes.get(node.ty.as_str()) {
            None => Cow::Borrowed(def),
            Some(shape) => {
                let mut own = def.clone();
                shape(node, &mut own);
                Cow::Owned(own)
            }
        })
    }

    /// Every type id, in order.
    pub fn ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.defs.keys().copied()
    }

    /// Every type, in id order.
    pub fn defs(&self) -> impl Iterator<Item = &NodeDef> {
        self.defs.values()
    }
}
