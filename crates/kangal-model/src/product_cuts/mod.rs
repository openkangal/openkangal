// SPDX-License-Identifier: AGPL-3.0-or-later
//! Holes drilled through the parts of a product after they are put together
//! (docs/design/product-cuts.md). A cut stands in the product: the files of
//! the parts stay as they are, and the product shows, weighs and exports the
//! parts with the hole in them.

mod shape;
mod stack;

pub use shape::{drilled, face_id, Drilled, Todo};
pub use stack::{met_by, tool_mesh, Met, PartHere};

use crate::kinematics::free_name;
use crate::product::{ComponentId, Placement, Product};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Shares the ids of components and constraints (`Product::next_id`).
pub type CutId = u64;

/// One hole, or several alike, through some parts of a product.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProductCut {
    pub id: CutId,
    /// `Drilling.1`.
    pub name: String,
    /// Where the holes begin, mm, in the frame of the product.
    pub points: Vec<[f64; 3]>,
    /// The way they go, unit.
    pub direction: [f64; 3],
    /// The parts that are drilled, in the order the drill meets them.
    #[serde(default)]
    pub targets: Vec<CutTarget>,
    /// The screw whose sizes were taken ("M8"); only said, the sizes are those
    /// of the parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screw: Option<String>,
    /// The last part has the hole for the thread of the screw.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tapped: bool,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// What a cut does to one part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CutTarget {
    /// The part: the instances of documents from the product down to it, each
    /// by its id in the document that holds it.
    pub path: Vec<ComponentId>,
    pub diameter: f64,
    /// How deep into the part, mm, with a drill point beyond. Absent: through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
    /// The seat of a screw head: its diameter and depth.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<[f64; 2]>,
    /// Where the part was in the product when it was drilled.
    #[serde(default)]
    pub at: Placement,
}

impl ProductCut {
    pub fn dir(&self) -> DVec3 {
        DVec3::from_array(self.direction).normalize_or_zero()
    }

    /// Finite, with a direction and a size for every part.
    pub fn sound(&self) -> bool {
        let finite = |v: &[f64]| v.iter().all(|x| x.is_finite());
        let size = |v: f64| v.is_finite() && v > 1e-3;
        !self.points.is_empty()
            && self.points.iter().all(|p| finite(p))
            && finite(&self.direction)
            && self.dir() != DVec3::ZERO
            && self.targets.iter().all(|t| {
                !t.path.is_empty()
                    && size(t.diameter)
                    && t.depth.is_none_or(size)
                    && t.head.is_none_or(|h| size(h[1]) && h[0] > t.diameter)
                    && t.at.transform().is_some()
            })
    }
}

impl Product {
    pub fn cut(&self, id: CutId) -> Option<&ProductCut> {
        self.cuts.iter().find(|c| c.id == id)
    }

    /// Adds `cut` under a new id and name.
    pub fn add_cut(&mut self, mut cut: ProductCut) -> CutId {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        cut.id = id;
        cut.name = free_name("Drilling", |n| self.cuts.iter().any(|c| c.name == n));
        self.cuts.push(cut);
        id
    }

    pub fn remove_cuts(&mut self, ids: &[u64]) {
        self.cuts.retain(|c| !ids.contains(&c.id));
    }

    /// Drops the parts that are gone; `ids` are the components left.
    pub(crate) fn prune_cuts(&mut self, ids: &[ComponentId]) {
        for c in &mut self.cuts {
            c.targets
                .retain(|t| t.path.first().is_some_and(|p| ids.contains(p)));
        }
        self.cuts.retain(|c| !c.targets.is_empty());
    }

    pub(crate) fn check_cuts(&self, seen: &mut Vec<u64>) -> Result<(), (&'static str, String)> {
        for c in &self.cuts {
            if seen.contains(&c.id) || c.id >= self.next_id {
                return Err(("chk_cut_id", c.id.to_string()));
            }
            seen.push(c.id);
            if !c.sound() {
                return Err(("chk_cut_values", c.name.clone()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
