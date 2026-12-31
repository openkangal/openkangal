// SPDX-License-Identifier: AGPL-3.0-or-later
//! Components of a product that are not loaded (docs/design/
//! large-products.md): what the product knows of a document without opening
//! it, and the rule that says which ones are.
//!
//! The box of a card is one in the document's own frame. Moved by a place,
//! a box that holds it is taken: never too small.

use crate::product::{Component, ComponentId, Product, Source};
use glam::DVec3;
use kangal_kernel::transform::Transform;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A box: its lowest and its highest corner.
pub type Bounds = [[f64; 3]; 2];

/// What a product keeps of a document it points to, as it was when the
/// product was last saved with it open: enough to draw a box, to list it and
/// to weigh it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Card {
    /// The box of what it shows, mm; none: it shows nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Bounds>,
    /// kg; none: not known, a body has no material.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass: Option<f64>,
    /// What lists say of it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub nomenclature: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub revision: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub material: String,
    /// The properties the user added.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub custom: BTreeMap<String, String>,
}

/// Which components are loaded: those that meet every condition. One nothing
/// is known of is loaded, not left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LoadRule {
    /// The name of the instance or of its document has this in it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The longest side of the box in the document's own frame is as long, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// The box is within the distance, mm, of the box of these.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub near: Option<Near>,
    /// So many at the most, the largest first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Near {
    pub of: Vec<ComponentId>,
    pub distance: f64,
}

/// What the dialog asks the workspace for (`Live::loading`).
#[derive(Clone, Debug, PartialEq)]
pub enum Loading {
    Unload(Vec<ComponentId>),
    Load(Vec<ComponentId>),
    All,
    Rule(LoadRule),
}

/// A component that is not loaded, as the view draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct CardBox {
    /// The component of the product it is, or is below of.
    pub component: ComponentId,
    pub corners: [DVec3; 8],
}

/// The edges of the box, by its corners.
const EDGES: [[usize; 2]; 12] = [
    [0, 1],
    [2, 3],
    [4, 5],
    [6, 7],
    [0, 2],
    [1, 3],
    [4, 6],
    [5, 7],
    [0, 4],
    [1, 5],
    [2, 6],
    [3, 7],
];

impl CardBox {
    pub fn edges(&self) -> [[DVec3; 2]; 12] {
        EDGES.map(|e| e.map(|k| self.corners[k]))
    }
}

/// The corners of `b` where `at` puts them; bit 0 of the place is x.
pub fn corners(b: &Bounds, at: &Transform) -> [DVec3; 8] {
    std::array::from_fn(|k| {
        let side = |axis: usize| b[k >> axis & 1][axis];
        at.point(DVec3::new(side(0), side(1), side(2)))
    })
}

/// A box along the axes that holds `b` moved by `at`: its middle moved, its
/// half sides by the sizes of the entries of the rotation.
pub fn moved(b: &Bounds, at: &Transform) -> Bounds {
    let (lo, hi) = (DVec3::from(b[0]), DVec3::from(b[1]));
    let middle = at.point((lo + hi) * 0.5);
    let half = (hi - lo) * 0.5;
    let r = at.rot;
    let reach = r.x_axis.abs() * half.x + r.y_axis.abs() * half.y + r.z_axis.abs() * half.z;
    [(middle - reach).to_array(), (middle + reach).to_array()]
}

/// How far two boxes are apart; 0: they touch or meet.
pub fn apart(a: &Bounds, b: &Bounds) -> f64 {
    let gap = |k: usize| (a[0][k] - b[1][k]).max(b[0][k] - a[1][k]).max(0.0);
    DVec3::new(gap(0), gap(1), gap(2)).length()
}

/// The box that holds both.
pub fn joined(a: Bounds, b: Bounds) -> Bounds {
    [
        std::array::from_fn(|k| a[0][k].min(b[0][k])),
        std::array::from_fn(|k| a[1][k].max(b[1][k])),
    ]
}

/// The longest side.
pub fn longest(b: &Bounds) -> f64 {
    (0..3).map(|k| b[1][k] - b[0][k]).fold(0.0, f64::max)
}

/// The instances of documents at `c` and below it, in this product.
fn leaves(c: &Component, out: &mut Vec<ComponentId>) {
    match &c.source {
        Source::Document(_) => out.push(c.id),
        Source::Component { components, .. } => components.iter().for_each(|c| leaves(c, out)),
    }
}

impl Product {
    /// What is known of the document component `c` shows.
    pub fn card(&self, c: &Component) -> Option<&Card> {
        self.cards.get(&*c.shown_id()?)
    }

    /// The instances of documents at `list` and below them, each once.
    pub fn instances_below(&self, list: &[ComponentId]) -> Vec<ComponentId> {
        let mut out = Vec::new();
        for c in list.iter().filter_map(|c| self.component(*c)) {
            leaves(c, &mut out);
        }
        let mut seen = BTreeSet::new();
        out.retain(|c| seen.insert(*c));
        out
    }

    /// The box of component `c` with all below it, in the product's frame.
    pub fn card_bounds(&self, c: ComponentId) -> Option<Bounds> {
        let one = |c: ComponentId| {
            let bounds = self.card(self.component(c)?)?.bounds?;
            Some(moved(&bounds, &self.world(c)?))
        };
        let all = self.instances_below(&[c]).into_iter();
        all.filter_map(one).reduce(joined)
    }

    /// The documents none of whose instances here is loaded: nothing looks
    /// for them.
    pub fn resting_documents(&self) -> BTreeSet<&str> {
        let all = self.all();
        let of = |unloaded: bool| {
            let some = all.iter().filter(move |c| c.unloaded == unloaded);
            some.filter_map(|c| c.document())
        };
        let mut out: BTreeSet<&str> = of(true).collect();
        for id in of(false) {
            out.remove(id);
        }
        out
    }

    /// Which instances are not loaded once `asked` is done, `true` for one
    /// that is not; only those that change. The error is a text id.
    pub fn loading(&self, asked: &Loading) -> Result<Vec<(ComponentId, bool)>, &'static str> {
        let every: Vec<ComponentId> = self.components.iter().map(|c| c.id).collect();
        let every = self.instances_below(&every);
        let wanted: Vec<(ComponentId, bool)> = match asked {
            Loading::Unload(list) | Loading::Load(list) => {
                let unload = matches!(asked, Loading::Unload(_));
                let list = self.instances_below(list);
                if list.is_empty() {
                    return Err("err_asm_loading_none");
                }
                list.into_iter().map(|c| (c, unload)).collect()
            }
            Loading::All => every.into_iter().map(|c| (c, false)).collect(),
            Loading::Rule(rule) => {
                let kept = self.met_by(rule, &every)?;
                let unload = |c: ComponentId| (c, !kept.contains(&c));
                every.into_iter().map(unload).collect()
            }
        };
        let changes = |(c, unload): &(ComponentId, bool)| {
            (self.component(*c)).is_some_and(|k| k.unloaded != *unload)
        };
        Ok(wanted.into_iter().filter(changes).collect())
    }

    /// Those of `list` that meet every condition of `rule`.
    fn met_by(
        &self,
        rule: &LoadRule,
        list: &[ComponentId],
    ) -> Result<BTreeSet<ComponentId>, &'static str> {
        let good = |v: f64| v.is_finite() && v >= 0.0;
        if !rule.size.is_none_or(good) || !rule.near.iter().all(|n| good(n.distance)) {
            return Err("err_asm_loading_number");
        }
        let centre = match &rule.near {
            Some(near) => {
                let boxes = near.of.iter().filter_map(|c| self.card_bounds(*c));
                let whole = boxes.reduce(joined).ok_or("err_asm_loading_near")?;
                Some((whole, near.distance))
            }
            None => None,
        };
        let name = rule.name.trim().to_lowercase();
        let named = |c: &Component| {
            let link = c.document().and_then(|id| self.link(id));
            c.instance.to_lowercase().contains(&name)
                || link.is_some_and(|l| l.name.to_lowercase().contains(&name))
        };
        let mut out = BTreeSet::new();
        let mut sized: Vec<(f64, ComponentId)> = Vec::new();
        for c in list.iter().filter_map(|c| self.component(*c)) {
            if !name.is_empty() && !named(c) {
                continue;
            }
            let bounds = self.card(c).and_then(|k| k.bounds);
            let (Some(own), Some(at)) = (bounds, self.world(c.id)) else {
                out.insert(c.id);
                continue;
            };
            let size = longest(&own);
            let near = |(x, r): &(Bounds, f64)| apart(x, &moved(&own, &at)) <= *r;
            if rule.size.is_none_or(|s| size >= s) && centre.iter().all(near) {
                sized.push((size, c.id));
            }
        }
        // The largest first; of the same size as they stand in the tree.
        sized.sort_by(|a, b| b.0.total_cmp(&a.0));
        let room = rule
            .most
            .map_or(usize::MAX, |n| n.saturating_sub(out.len()));
        out.extend(sized.into_iter().take(room).map(|(_, c)| c));
        Ok(out)
    }
}

#[cfg(test)]
#[path = "unloaded_tests.rs"]
mod tests;
