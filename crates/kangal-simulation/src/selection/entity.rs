// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a selection box holds: a reference to a body, face, edge or vertex.
//! Design note: docs/design/analysis-conditions.md.

use serde::{Deserialize, Serialize};

/// The kind of a piece of geometry a condition can stand on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Body,
    Face,
    Edge,
    Vertex,
}

impl EntityKind {
    pub fn word(self) -> &'static str {
        match self {
            EntityKind::Body => "body",
            EntityKind::Face => "face",
            EntityKind::Edge => "edge",
            EntityKind::Vertex => "vertex",
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            EntityKind::Body => "bodies",
            EntityKind::Face => "faces",
            EntityKind::Edge => "edges",
            EntityKind::Vertex => "vertices",
        }
    }

    /// "1 face", "3 faces".
    pub fn count(self, n: usize) -> String {
        format!("{n} {}", if n == 1 { self.word() } else { self.plural() })
    }
}

/// A persistent reference. `body` and `id` are texts only the host
/// understands; `label` is what the entity was called when it was picked and
/// serves only to say which one was lost.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityRef {
    pub kind: EntityKind,
    /// The body the entity lies on.
    pub body: String,
    /// The entity on that body; empty for the body itself.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

impl EntityRef {
    pub fn new(kind: EntityKind, body: &str, id: &str, label: &str) -> Self {
        Self {
            kind,
            body: body.into(),
            id: id.into(),
            label: label.into(),
        }
    }

    pub fn body(body: &str, label: &str) -> Self {
        Self::new(EntityKind::Body, body, "", label)
    }

    pub fn face(body: &str, id: &str, label: &str) -> Self {
        Self::new(EntityKind::Face, body, id, label)
    }

    /// What makes two references the same entity: all but the label.
    pub fn key(&self) -> (EntityKind, &str, &str) {
        (self.kind, &self.body, &self.id)
    }

    pub fn same(&self, other: &EntityRef) -> bool {
        self.key() == other.key()
    }

    /// The label, or the id where the host gave none.
    pub fn shown(&self) -> &str {
        match (self.label.is_empty(), self.id.is_empty()) {
            (false, _) => &self.label,
            (true, false) => &self.id,
            (true, true) => &self.body,
        }
    }
}

/// Appends the references that are not in the list yet.
pub(crate) fn add_new(list: &mut Vec<EntityRef>, more: impl IntoIterator<Item = EntityRef>) {
    let mut seen: std::collections::HashSet<(EntityKind, String, String)> =
        list.iter().map(owned_key).collect();
    for e in more {
        if seen.insert(owned_key(&e)) {
            list.push(e);
        }
    }
}

fn owned_key(e: &EntityRef) -> (EntityKind, String, String) {
    (e.kind, e.body.clone(), e.id.clone())
}
