// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Profile box of Pad, Pocket, Shaft and Groove
//! (docs/design/part-options.md §2): a sketch, a planar face, or a planar
//! curve of a surface workbench; and the Outlines box under More, which
//! takes some of the sketch's outlines only.

use crate::command::{Cx, Field, FieldValue, Pick, SelItem};
use crate::doc::{Document, FeatureId, FeatureKind, ProfileSource, Reference};
use crate::naming::SubName;
use crate::sketch::{ElementId, Sketch};
use std::borrow::Cow;

/// The Outlines row: the elements that stand for the outlines used.
pub const OUTLINES: &str = "f_profile_outlines";

/// What the boxes hold.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileBox {
    /// The profile's sketch, or the feature that made the face or curve.
    owner: Option<FeatureId>,
    /// The face or curve, when the profile is no sketch.
    geometry: Option<Reference>,
    /// The elements in the Outlines box; empty: the whole sketch.
    outlines: Vec<ElementId>,
    /// What the Profile box shows, as of the last update.
    shown: Option<Pick>,
}

impl ProfileBox {
    pub fn of(sketch: FeatureId, source: &Option<ProfileSource>) -> ProfileBox {
        let mut out = ProfileBox {
            owner: Some(sketch),
            ..ProfileBox::default()
        };
        match source {
            Some(ProfileSource::Elements(e)) => out.outlines = e.clone(),
            Some(ProfileSource::Geometry(r)) => out.geometry = Some(r.clone()),
            None => {}
        }
        out
    }

    /// The feature a definition stores as its `sketch`.
    pub fn owner(&self) -> Option<FeatureId> {
        self.owner
    }

    /// The sketch, when the profile is one.
    pub fn sketch(&self) -> Option<FeatureId> {
        self.owner.filter(|_| self.geometry.is_none())
    }

    /// The `profile` of the definition.
    pub fn source(&self) -> Option<ProfileSource> {
        match (&self.geometry, self.outlines.as_slice()) {
            (Some(r), _) => Some(ProfileSource::Geometry(r.clone())),
            (None, []) => None,
            (None, some) => Some(ProfileSource::Elements(some.to_vec())),
        }
    }

    /// Does it use the Outlines box?
    pub fn is_partial(&self) -> bool {
        !self.outlines.is_empty()
    }

    pub fn clear(&mut self) {
        *self = ProfileBox::default();
    }

    pub fn set_sketch(&mut self, sketch: FeatureId) {
        if self.sketch() != Some(sketch) {
            *self = ProfileBox::of(sketch, &None);
        }
    }

    /// A pick into the Profile box; `false` when it is no profile. A sketch
    /// in the box is replaced by another sketch only: a face clicked by the
    /// way does not take its place (empty the box first).
    pub fn take(&mut self, doc: &Document, item: &SelItem) -> bool {
        let geometry = match item {
            SelItem::Feature(id) if doc.sketch(*id).is_some() => {
                self.set_sketch(*id);
                return true;
            }
            _ if self.sketch().is_some() => return false,
            SelItem::Feature(id) => Reference::Plane(*id),
            // The edge of a curve stands for the whole curve.
            SelItem::Sub {
                name: SubName::Edge(_),
                feature,
            } => Reference::Plane(*feature),
            SelItem::Sub {
                name: name @ SubName::Face(_),
                ..
            } => Reference::Sub(name.clone()),
            _ => return false,
        };
        let Some(&owner) = geometry.features().first() else {
            return false;
        };
        *self = ProfileBox {
            owner: Some(owner),
            geometry: Some(geometry),
            ..ProfileBox::default()
        };
        true
    }

    /// A pick into the Outlines box: the element in, or out when it is in.
    pub fn take_outline(&mut self, item: &SelItem) -> bool {
        match item {
            SelItem::Element { sketch, id } if self.sketch() == Some(*sketch) => {
                match self.outlines.iter().position(|e| e == id) {
                    Some(at) => {
                        self.outlines.remove(at);
                    }
                    None => self.outlines.push(*id),
                }
                true
            }
            _ => false,
        }
    }

    pub fn clear_outlines(&mut self) {
        self.outlines.clear();
    }

    /// The curves of the sketch the profile is, for its analysis.
    pub fn used<'a>(&self, doc: &'a Document) -> Option<Cow<'a, Sketch>> {
        let sketch = doc.sketch(self.sketch()?)?;
        if self.outlines.is_empty() {
            return Some(Cow::Borrowed(sketch));
        }
        crate::profile_source::outlines(sketch, &self.outlines)
            .ok()
            .map(Cow::Owned)
    }

    pub fn sync(&mut self, cx: &Cx) {
        self.shown = match &self.geometry {
            Some(r) => Some(crate::transformation::pick_of(cx, r)),
            None => self.owner.map(Pick::Feature),
        };
    }

    /// What the Profile box shows.
    pub fn filled(&self) -> Option<Pick> {
        self.owner
            .and(self.shown)
            .or(self.sketch().map(Pick::Feature))
    }

    /// The Outlines row, while the profile is a sketch.
    pub fn outlines_row(&self, active: bool) -> Option<Field> {
        let sketch = self.sketch()?;
        Some(Field {
            key: OUTLINES,
            value: FieldValue::Slot {
                filled: match self.outlines.as_slice() {
                    [] => None,
                    [one] => Some(Pick::Element(sketch, *one)),
                    many => Some(Pick::Several(many.len())),
                },
                active,
            },
        })
    }

    /// The consumed sketch goes to the hidden space; a face's
    /// body and a surface stay shown.
    pub fn hide(&self, cx: &mut Cx) {
        if let Some(f) = self.sketch().and_then(|id| cx.doc.feature_mut(id)) {
            if matches!(f.kind, FeatureKind::Sketch(_)) {
                f.hidden = true;
            }
        }
    }
}
