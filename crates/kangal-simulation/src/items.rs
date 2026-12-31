// SPDX-License-Identifier: AGPL-3.0-or-later
//! The items of an analysis document and their stored form
//! (docs/design/study-frame.md, "Items"). Every item has a permanent id
//! from one counter, never used again. What only the host understands (the
//! link to a part, the reference to a face, mesh settings) is kept as
//! plain JSON values, so this crate needs none of its types.

use crate::feeds::Feed;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The id of an item, unique in its document, never used again.
pub type ItemId = u64;

/// Named values the host or a kind of study understands.
pub type Settings = Map<String, Value>;

fn yes() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

/// A face, edge or point something stands on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Support {
    /// The name it was shown with when it was picked; only for messages.
    pub label: String,
    /// The host's permanent reference (body, name of the face, ...).
    #[serde(flatten)]
    pub reference: Settings,
}

/// A restraint, load, mass or local mesh size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    pub id: ItemId,
    pub name: String,
    /// The key of a [`crate::ConditionRule`] (`clamp`, `pressure`).
    pub kind: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supports: Vec<Support>,
    /// Numbers as evaluated, in mm, N, MPa, s, K, kg. A value that is not
    /// known yet is absent or null, never zero.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub values: Settings,
    /// Switched off, it counts for nothing.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub active: bool,
}

/// What was computed, and from what.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Done {
    /// The stamp of the input it was computed from.
    pub stamp: String,
    /// Numbers to show without the results file (nodes, extremes, ...).
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub summary: Settings,
}

/// The shape the studies work on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    pub id: ItemId,
    pub name: String,
    /// The host's link to the part or product. Not in any stamp: the
    /// fingerprint of the shape ([`crate::GeometryNow`]) is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Value>,
    /// What decides the shape besides the source (body, faces left out).
    /// All of it is in the stamp, so it holds no names or labels.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub settings: Settings,
}

/// The materials of a geometry's bodies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaterialSet {
    pub id: ItemId,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry: Option<ItemId>,
    /// The host's record of materials of its own; absent: as in the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<Value>,
}

/// A mesh of a geometry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub id: ItemId,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry: Option<ItemId>,
    /// Method, sizes, order. All of it is in the stamp.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub settings: Settings,
    /// Local sizes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local: Vec<Condition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<Done>,
}

/// The solution of a study. The item is there from the start, so what
/// refers to it (tree rows, reports) survives every Compute.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Solution {
    pub id: ItemId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<Done>,
}

/// A way to look at the results: an image, a probe, a path, a sensor. In
/// no stamp.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub id: ItemId,
    pub name: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub settings: Settings,
}

/// One computation: what it uses, its setup, its solution.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Study {
    pub id: ItemId,
    pub name: String,
    /// The key of a [`crate::StudyKind`] (`static`, `frequency`).
    pub kind: String,
    /// Absent when the shared item was deleted: something is missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry: Option<ItemId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<ItemId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<ItemId>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub options: Settings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<Condition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub feeds: Vec<Feed>,
    pub solution: Solution,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<View>,
}

impl Study {
    /// The conditions that are switched on.
    pub fn active(&self) -> impl Iterator<Item = &Condition> {
        self.conditions.iter().filter(|c| c.active)
    }
}

/// Where the card of an item stands in the graph view. A list and not a
/// map: maps with number keys cannot be read back through a flattened
/// member.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub item: ItemId,
    pub at: [f64; 2],
}

/// An analysis document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    #[serde(default)]
    pub geometries: Vec<Geometry>,
    #[serde(default)]
    pub materials: Vec<MaterialSet>,
    #[serde(default)]
    pub meshes: Vec<Mesh>,
    #[serde(default)]
    pub studies: Vec<Study>,
    /// Optional; items without an entry are laid out by the view.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layout: Vec<Position>,
    /// Above every id in use.
    pub next_id: ItemId,
    /// Per base name (`Static`), how many were made.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, u32>,
}

/// What an id stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Geometry,
    Material,
    Mesh,
    Study,
    Solution,
    /// A local size of a mesh, or a condition of a study.
    Condition,
    View,
}

impl Default for Analysis {
    fn default() -> Self {
        Self::new()
    }
}

impl Analysis {
    /// A document with nothing in it.
    pub fn new() -> Self {
        Analysis {
            geometries: Vec::new(),
            materials: Vec::new(),
            meshes: Vec::new(),
            studies: Vec::new(),
            layout: Vec::new(),
            next_id: 1,
            counters: BTreeMap::new(),
        }
    }

    pub fn geometry(&self, id: ItemId) -> Option<&Geometry> {
        self.geometries.iter().find(|i| i.id == id)
    }

    pub fn geometry_mut(&mut self, id: ItemId) -> Option<&mut Geometry> {
        self.geometries.iter_mut().find(|i| i.id == id)
    }

    pub fn material(&self, id: ItemId) -> Option<&MaterialSet> {
        self.materials.iter().find(|i| i.id == id)
    }

    pub fn material_mut(&mut self, id: ItemId) -> Option<&mut MaterialSet> {
        self.materials.iter_mut().find(|i| i.id == id)
    }

    pub fn mesh(&self, id: ItemId) -> Option<&Mesh> {
        self.meshes.iter().find(|i| i.id == id)
    }

    pub fn mesh_mut(&mut self, id: ItemId) -> Option<&mut Mesh> {
        self.meshes.iter_mut().find(|i| i.id == id)
    }

    pub fn study(&self, id: ItemId) -> Option<&Study> {
        self.studies.iter().find(|i| i.id == id)
    }

    pub fn study_mut(&mut self, id: ItemId) -> Option<&mut Study> {
        self.studies.iter_mut().find(|i| i.id == id)
    }

    /// A restraint, load, mass or local size.
    pub fn condition(&self, id: ItemId) -> Option<&Condition> {
        (self.studies.iter().flat_map(|s| &s.conditions))
            .chain(self.meshes.iter().flat_map(|m| &m.local))
            .find(|c| c.id == id)
    }

    pub fn condition_mut(&mut self, id: ItemId) -> Option<&mut Condition> {
        (self.studies.iter_mut().flat_map(|s| &mut s.conditions))
            .chain(self.meshes.iter_mut().flat_map(|m| &mut m.local))
            .find(|c| c.id == id)
    }

    /// Every id in use, with what it stands for and the item it belongs to
    /// (itself for a shared item or a study).
    pub fn ids(&self) -> Vec<(ItemId, ItemKind, ItemId)> {
        let mut out = Vec::new();
        out.extend((self.geometries.iter()).map(|i| (i.id, ItemKind::Geometry, i.id)));
        out.extend((self.materials.iter()).map(|i| (i.id, ItemKind::Material, i.id)));
        for m in &self.meshes {
            out.push((m.id, ItemKind::Mesh, m.id));
            out.extend((m.local.iter()).map(|c| (c.id, ItemKind::Condition, m.id)));
        }
        for s in &self.studies {
            out.push((s.id, ItemKind::Study, s.id));
            out.push((s.solution.id, ItemKind::Solution, s.id));
            out.extend((s.conditions.iter()).map(|c| (c.id, ItemKind::Condition, s.id)));
            out.extend((s.views.iter()).map(|v| (v.id, ItemKind::View, s.id)));
        }
        out
    }

    /// What `id` stands for, and the item it belongs to.
    pub fn item(&self, id: ItemId) -> Option<(ItemKind, ItemId)> {
        (self.ids().into_iter())
            .find(|i| i.0 == id)
            .map(|(_, kind, owner)| (kind, owner))
    }

    /// A new id.
    pub fn take_id(&mut self) -> ItemId {
        self.next_id += 1;
        self.next_id - 1
    }

    /// The next name `<base>.<n>`.
    pub fn next_name(&mut self, base: &str) -> String {
        let n = self.counters.entry(base.to_owned()).or_insert(0);
        *n += 1;
        format!("{base}.{n}")
    }
}
