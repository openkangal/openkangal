// SPDX-License-Identifier: AGPL-3.0-or-later
//! The features of a product (docs/design/product-features.md): rows of
//! components that keep to a number and a pitch or to the pattern of a part,
//! and mirrored components that stay the image of their original. They stand
//! beside the constraints; Update brings the components to where they want
//! them (`settle`).

pub mod places;
pub mod settle;
#[cfg(test)]
mod tests;

use crate::asm_constraint::ElementRef;
use crate::asm_requests::{Layout, MultiSettings};
use crate::doc::FeatureId;
use crate::params::ParamKind;
use crate::product::{ComponentId, Product};
use glam::DVec3;
use kangal_kernel::transform::Transform;
use serde::{Deserialize, Serialize};

/// The id of a feature of a product, from the same counter as components.
pub type RowId = u64;

/// Which place of a row: the count along it and across it from the original
/// (0, 0), or the number of the copy in the pattern of a part and 0. Never the
/// place in a list, so that a copy stays the same one when others go.
pub type PlaceKey = [u32; 2];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ProductFeature {
    Row(Row),
    Twin(Twin),
}

impl ProductFeature {
    pub fn id(&self) -> RowId {
        match self {
            ProductFeature::Row(r) => r.id,
            ProductFeature::Twin(t) => t.id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            ProductFeature::Row(r) => &r.name,
            ProductFeature::Twin(t) => &t.name,
        }
    }
}

/// Copies of components at places that are worked out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub id: RowId,
    pub name: String,
    /// The originals: they go together to each place.
    pub of: Vec<ComponentId>,
    pub motion: RowMotion,
    /// The copies made, by place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<RowCopy>,
    /// The places without a copy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<PlaceKey>,
}

/// The copies at one place, one for each original.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RowCopy {
    pub place: PlaceKey,
    pub components: Vec<ComponentId>,
}

/// Where the places of a row come from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RowMotion {
    Spaced(Spaced),
    Pattern(OnPattern),
}

/// A number and a pitch of its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spaced {
    pub settings: MultiSettings,
    /// The element that gives the direction or the axis, else an axis of the
    /// product that holds the originals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<ElementRef>,
}

/// The pattern of a feature in a part of the product.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OnPattern {
    /// The component that shows the part, and the way down to it in a
    /// sub-product document.
    pub component: ComponentId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<ComponentId>,
    /// The pattern, in the part.
    pub pattern: FeatureId,
    /// The number of the copy the originals sit on; 1: what is patterned.
    pub base: u32,
}

/// How the image of a component is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TwinWay {
    /// A part of its own, whose solids follow those of the original.
    Mirrored,
    /// The same part, which is its own mirror image.
    Turned,
    /// The same part at the mirrored place: no mirror image.
    Moved,
}

/// A component that is the mirror image of another.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Twin {
    pub id: RowId,
    pub name: String,
    pub of: ComponentId,
    pub image: ComponentId,
    pub way: TwinWay,
    /// The plane, in the frame of the product: a point and its normal.
    pub origin: DVec3,
    pub normal: DVec3,
    /// The face the plane is read from again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<ElementRef>,
}

/// A pattern as the part has it now.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternPlaces {
    /// From the part's own frame to that of the component that shows it.
    pub inside: Transform,
    /// The motion of each copy from what is patterned, by its number; the
    /// original among them as 1. Copies that are mirrored are not here.
    pub places: Vec<(u32, Transform)>,
}

/// What the rows and twins need of other documents, as the last sync of the
/// workspace found it (`Live::followed`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Followed {
    pub patterns: Vec<(RowId, Result<PatternPlaces, &'static str>)>,
    /// The plane about which the part of a turned twin is its own image: a
    /// point and its normal; none any more.
    pub own_planes: Vec<(RowId, Option<(DVec3, DVec3)>)>,
}

impl Row {
    /// The values a formula can give: their path, kind and value.
    pub fn params(&self) -> Vec<(&'static str, ParamKind, f64)> {
        let RowMotion::Spaced(Spaced { settings: s, .. }) = &self.motion else {
            return Vec::new();
        };
        let mut out = vec![("Count", ParamKind::Integer, s.count as f64)];
        match s.layout {
            Layout::Around => out.push(("Angle", ParamKind::Angle, s.angle)),
            _ => out.push(("Spacing", ParamKind::Length, s.spacing)),
        }
        if s.layout == Layout::Grid {
            out.push(("Rows", ParamKind::Integer, s.rows as f64));
            out.push(("RowSpacing", ParamKind::Length, s.row_spacing));
        }
        out
    }

    /// Writes the value at `path`; false when the row has none there.
    pub fn set_param(&mut self, path: &str, v: f64) -> bool {
        if !self.params().iter().any(|p| p.0 == path) {
            return false;
        }
        let RowMotion::Spaced(Spaced { settings: s, .. }) = &mut self.motion else {
            return false;
        };
        let whole = |v: f64| (v.round() as i64).clamp(1, crate::asm_requests::MOST_COPIES);
        match path {
            "Count" => s.count = whole(v),
            "Rows" => s.rows = whole(v),
            "Spacing" => s.spacing = v,
            "RowSpacing" => s.row_spacing = v,
            _ => s.angle = v,
        }
        true
    }

    /// The number a person gives the place `key`: the original of a row of
    /// its own is 1, in a grid `3/2` is the third in the second row; in a
    /// pattern it is the number of the copy there.
    pub fn place_text(&self, key: PlaceKey) -> String {
        match &self.motion {
            RowMotion::Pattern(_) => key[0].to_string(),
            RowMotion::Spaced(s) if s.settings.layout == Layout::Grid => {
                format!("{}/{}", key[0] + 1, key[1] + 1)
            }
            RowMotion::Spaced(_) => (key[0] + 1).to_string(),
        }
    }

    /// The places written as `2, 5` or `3/2, 1/4`. None: a word is none.
    pub fn places_of(&self, text: &str) -> Option<Vec<PlaceKey>> {
        let own = matches!(self.motion, RowMotion::Spaced(_));
        let less = |n: &str| -> Option<u32> { n.trim().parse::<u32>().ok()?.checked_sub(1) };
        let mut out = Vec::new();
        for word in text.split([',', ';', ' ']).filter(|w| !w.is_empty()) {
            let key = match (own, word.split_once('/')) {
                (true, Some((a, b))) => [less(a)?, less(b)?],
                (true, None) => [less(word)?, 0],
                (false, _) => [word.parse().ok()?, 0],
            };
            if !out.contains(&key) {
                out.push(key);
            }
        }
        Some(out)
    }
}

impl Product {
    pub fn feature_of(&self, id: RowId) -> Option<&ProductFeature> {
        self.features.iter().find(|f| f.id() == id)
    }

    pub fn row(&self, id: RowId) -> Option<&Row> {
        self.features.iter().find_map(|f| match f {
            ProductFeature::Row(r) if r.id == id => Some(r),
            _ => None,
        })
    }

    pub fn row_mut(&mut self, id: RowId) -> Option<&mut Row> {
        self.features.iter_mut().find_map(|f| match f {
            ProductFeature::Row(r) if r.id == id => Some(r),
            _ => None,
        })
    }

    /// Adds what `make` gives for a new id and a name free in the product.
    pub fn add_feature(
        &mut self,
        base: &str,
        make: impl FnOnce(RowId, String) -> ProductFeature,
    ) -> RowId {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let name = (1..)
            .map(|k| format!("{base}.{k}"))
            .find(|n| !self.features.iter().any(|f| f.name() == n))
            .expect("a free name");
        self.features.push(make(id, name));
        id
    }

    /// Takes the features `ids` away; their components stay as they are.
    pub fn remove_features(&mut self, ids: &[RowId]) {
        self.features.retain(|f| !ids.contains(&f.id()));
    }

    /// The row and the place that hold component `c`, and the original it is
    /// a copy of.
    pub fn copied_in(&self, c: ComponentId) -> Option<(RowId, PlaceKey, ComponentId)> {
        self.features.iter().find_map(|f| {
            let ProductFeature::Row(r) = f else {
                return None;
            };
            r.copies.iter().find_map(|k| {
                let i = k.components.iter().position(|x| *x == c)?;
                Some((r.id, k.place, *r.of.get(i)?))
            })
        })
    }

    /// The original that component `c` goes with: itself for one that is in
    /// no row. A copy of a copy goes with the first of them.
    pub fn leader(&self, c: ComponentId) -> ComponentId {
        let mut at = c;
        for _ in 0..self.features.len() {
            match self.copied_in(at) {
                Some((.., of)) => at = of,
                None => break,
            }
        }
        at
    }

    /// Does component `c` stand where a twin puts it?
    pub fn is_image(&self, c: ComponentId) -> bool {
        (self.features.iter()).any(|f| matches!(f, ProductFeature::Twin(t) if t.image == c))
    }

    /// `moved` with the copies of what moves: they go the same way.
    pub fn with_copies(
        &self,
        moved: Vec<(ComponentId, Transform)>,
    ) -> Vec<(ComponentId, Transform)> {
        let mut out = moved;
        if out.is_empty() || self.features.is_empty() {
            return out;
        }
        let copies = self.features.iter().filter_map(|f| match f {
            ProductFeature::Row(r) => Some(r.copies.iter().flat_map(|k| &k.components)),
            ProductFeature::Twin(_) => None,
        });
        for &c in copies.flatten() {
            if out.iter().any(|(k, _)| *k == c) {
                continue;
            }
            let leader = self.leader(c);
            let Some((_, to)) = out.iter().find(|(k, _)| *k == leader) else {
                continue;
            };
            if let (Some(from), Some(at)) = (self.world(leader), self.world(c)) {
                let motion = from.inverse().then(to);
                out.push((c, at.then(&motion)));
            }
        }
        out
    }

    /// Sets component `c` free: its place is left out of its row, or its
    /// twin is dropped. It stays where it is. False: nothing held it.
    pub fn set_free(&mut self, c: ComponentId) -> bool {
        let before = self.features.len();
        (self.features).retain(|f| !matches!(f, ProductFeature::Twin(t) if t.image == c));
        let mut freed = self.features.len() != before;
        for f in &mut self.features {
            let ProductFeature::Row(r) = f else { continue };
            let gone = r.copies.iter().position(|k| k.components.contains(&c));
            if let Some(i) = gone {
                r.left_out.push(r.copies.remove(i).place);
                freed = true;
            }
        }
        freed
    }

    /// After components went: a copy that was deleted leaves its place out,
    /// an original that was deleted takes itself out of the row. What has
    /// nothing left to follow is dropped. `ids`: the components there are.
    pub(crate) fn prune_features(&mut self, ids: &[ComponentId]) {
        let there = |c: &ComponentId| ids.contains(c);
        self.features.retain_mut(|f| match f {
            ProductFeature::Twin(t) => there(&t.of) && there(&t.image),
            ProductFeature::Row(r) => {
                for i in (0..r.of.len()).rev() {
                    if !there(&r.of[i]) {
                        r.of.remove(i);
                        for k in &mut r.copies {
                            if i < k.components.len() {
                                k.components.remove(i);
                            }
                        }
                    }
                }
                let left_out = &mut r.left_out;
                r.copies.retain(|k| {
                    let whole = k.components.iter().all(there);
                    if !whole {
                        left_out.push(k.place);
                    }
                    whole
                });
                let source = match &r.motion {
                    RowMotion::Pattern(on) => there(&on.component),
                    RowMotion::Spaced(_) => true,
                };
                source && !r.of.is_empty()
            }
        });
    }

    /// Do the features hold together? `seen`: the ids in use. The name of one
    /// that does not.
    pub(crate) fn check_features(&self, seen: &mut Vec<u64>) -> Result<(), String> {
        for f in &self.features {
            let sound = match f {
                ProductFeature::Row(r) => {
                    !r.of.is_empty()
                        && r.of.iter().all(|c| self.component(*c).is_some())
                        && r.copies.iter().all(|k| {
                            k.components.len() == r.of.len()
                                && k.components.iter().all(|c| self.component(*c).is_some())
                                && !k.components.iter().any(|c| r.of.contains(c))
                        })
                }
                ProductFeature::Twin(t) => {
                    t.of != t.image
                        && [t.of, t.image].iter().all(|c| self.component(*c).is_some())
                        && t.normal.length() > 1e-9
                        && t.origin.is_finite()
                }
            };
            if !sound || seen.contains(&f.id()) || f.id() >= self.next_id {
                return Err(f.name().to_owned());
            }
            seen.push(f.id());
        }
        Ok(())
    }
}
