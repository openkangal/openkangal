// SPDX-License-Identifier: AGPL-3.0-or-later
//! The box "All edges between" of the dress-ups: two features picked one
//! after the other, in the tree or by a face each made, add all edges between
//! them to the objects (docs/design/fillet-options.md).

use super::dress_up_command::on_own_body;
use crate::command::{Cx, Field, FieldValue, Pick, SelFilter, SelItem};
use crate::doc::{Between, ChamferObject, FeatureId};
use crate::dress_up::between::{edges, has_faces};
use crate::naming::SubName;

pub const KEY: &str = "f_between";
pub const FILTER: SelFilter = SelFilter::TreeNode;

/// What the box holds beside the pairs, which are among the objects.
#[derive(Default)]
pub struct BetweenBox {
    /// It takes the next pick.
    pub active: bool,
    /// The feature picked first, while the second is awaited.
    first: Option<FeatureId>,
}

fn pairs(objects: &[ChamferObject]) -> usize {
    let pair = |o: &&ChamferObject| matches!(o, ChamferObject::Between(_));
    objects.iter().filter(pair).count()
}

/// Do the objects hold a pair? The box then stands open to the eye.
pub fn is_used(objects: &[ChamferObject]) -> bool {
    pairs(objects) > 0
}

impl BetweenBox {
    /// The row: how many pairs there are, the one begun among them, or the
    /// feature picked first of the only one.
    pub fn row(&self, objects: &[ChamferObject]) -> Field {
        let filled = match (pairs(objects), self.first) {
            (0, first) => first.map(Pick::Feature),
            (n, first) => Some(Pick::Several(n + usize::from(first.is_some()))),
        };
        Field {
            key: KEY,
            value: FieldValue::Slot {
                filled,
                active: self.active,
            },
        }
    }

    pub fn prompt(&self) -> &'static str {
        match self.first {
            None => "prompt_between_first",
            Some(_) => "prompt_between_second",
        }
    }

    /// Another box takes the picks.
    pub fn leave(&mut self) {
        *self = BetweenBox::default();
    }

    /// A click on the box: it takes the picks; clicked again it empties
    /// (`empties`: not when a script only makes sure that it is active).
    pub fn press(&mut self, objects: &mut Vec<ChamferObject>, empties: bool) {
        if !self.active {
            self.active = true;
        } else if empties && self.first.take().is_none() {
            objects.retain(|o| !matches!(o, ChamferObject::Between(_)));
        }
    }

    /// A pick: the first feature, or the second, which adds the pair or
    /// takes it out when it is there. The first one again lets it go.
    pub fn pick(
        &mut self,
        cx: &Cx,
        editing: Option<FeatureId>,
        objects: &mut Vec<ChamferObject>,
        item: &SelItem,
    ) -> Result<(), &'static str> {
        let feature = match item {
            SelItem::Feature(id) => *id,
            SelItem::Sub { feature, .. } if !on_own_body(cx, editing, *feature) => {
                return Err("err_other_body")
            }
            SelItem::Sub {
                name: SubName::Face(face),
                ..
            // A copy's face stands for what was copied, so for all copies.
            } => face.instance.map_or(face.feature, |i| i.of),
            _ => return Err("err_between_kind"),
        };
        let input = cx.build.input(&cx.doc, editing);
        let solid = input.as_deref().ok_or("err_between_no_faces")?;
        if !has_faces(solid, feature) {
            return Err("err_between_no_faces");
        }
        let Some(first) = self.first else {
            self.first = Some(feature);
            return Ok(());
        };
        let Some(pair) = Between::new(first, feature) else {
            self.first = None;
            return Ok(());
        };
        let object = ChamferObject::Between(pair);
        if let Some(i) = objects.iter().position(|o| *o == object) {
            objects.remove(i);
        } else if edges(solid, &pair).is_empty() {
            // The first stays: another second one may meet it.
            return Err("err_between_none");
        } else {
            objects.push(object);
        }
        self.first = None;
        Ok(())
    }

    /// The first feature, to be shown in the tree and the view.
    pub fn shown(&self) -> Option<SelItem> {
        self.first.map(SelItem::Feature)
    }
}
