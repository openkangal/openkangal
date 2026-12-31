// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces a failure names, shown in the view while the dialog says why
//! the feature cannot be made (docs/design/features.md §11): the words of
//! a [`Failure`] name them, and each word leads back to its face.

use crate::body::{Failure, Word};
use crate::command::{ModelCx, SelItem};
use crate::naming::{FaceName, Instance, SubName};
use crate::sketch::ElementId;

impl Failure {
    /// The faces its detail names, each once, in the order they are named.
    pub fn faces(&self) -> Vec<FaceName> {
        let mut faces = Vec::new();
        for word in self.detail.iter().flat_map(|d| &d.0) {
            let Word::Face {
                id,
                role,
                element,
                piece,
                instance,
                ..
            } = word
            else {
                continue;
            };
            let name = FaceName {
                feature: *id,
                role: *role,
                element: ElementId(*element),
                piece: *piece,
                instance: instance.as_ref().map(|(number, of, _)| Instance {
                    of: *of,
                    number: *number,
                }),
                seen: None,
            };
            if !faces.contains(&name) {
                faces.push(name);
            }
        }
        faces
    }

    /// The faces it names that exist in the displayed bodies, as items the
    /// view draws highlighted.
    pub fn shown(&self, cx: &dyn ModelCx) -> Vec<SelItem> {
        self.faces()
            .into_iter()
            .filter_map(|face| {
                let name = SubName::Face(face);
                let shape = cx
                    .build()
                    .shapes
                    .iter()
                    .find(|shape| shape.resolve(&name).is_ok())?;
                Some(SelItem::Sub {
                    feature: shape.owner(&name),
                    name,
                })
            })
            .collect()
    }
}
