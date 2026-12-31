// SPDX-License-Identifier: AGPL-3.0-or-later
//! A box of the windows for printing that takes several faces of the body:
//! a click puts a face in, another one takes it out.

use crate::build::ShapeData;
use crate::command::{Cx, FieldValue, Pick, SelItem};
use crate::doc::FeatureId;
use crate::naming::{FaceName, SubName, SubRef};

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct FaceBox {
    pub faces: Vec<FaceName>,
}

/// The face `item` stands for when it is one of `body`.
pub(super) fn face_of(cx: &Cx, body: Option<FeatureId>, item: &SelItem) -> Option<FaceName> {
    let SelItem::Sub {
        name: SubName::Face(face),
        ..
    } = item
    else {
        return None;
    };
    (super::subject::picked(cx, item) == body).then_some(*face)
}

/// The number of `face` in `shape`; `None`: it is gone.
pub(super) fn index(shape: &ShapeData, face: &FaceName) -> Option<usize> {
    match shape.resolve(&SubName::Face(*face)) {
        Ok(SubRef::Face(f)) => Some(f),
        _ => None,
    }
}

impl FaceBox {
    pub fn take(&mut self, face: FaceName) {
        match self.faces.iter().position(|f| *f == face) {
            Some(at) => drop(self.faces.remove(at)),
            None => self.faces.push(face),
        }
    }

    pub fn row(&self, active: bool) -> FieldValue {
        let filled = match self.faces[..] {
            [] => None,
            [one] => Some(Pick::Face(one)),
            ref more => Some(Pick::Several(more.len())),
        };
        FieldValue::Slot { filled, active }
    }

    /// The faces by their numbers in `shape`, and how many are gone.
    pub fn found(&self, shape: &ShapeData) -> (Vec<usize>, usize) {
        let all: Vec<usize> = (self.faces.iter())
            .filter_map(|f| index(shape, f))
            .collect();
        let gone = self.faces.len() - all.len();
        (all, gone)
    }

    pub fn held(&self, body: Option<FeatureId>) -> Vec<SelItem> {
        let item = |face: &FaceName| {
            Some(SelItem::Sub {
                feature: body?,
                name: SubName::Face(*face),
            })
        };
        self.faces.iter().filter_map(item).collect()
    }
}
