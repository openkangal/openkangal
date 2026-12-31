// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the dialogs that compare shapes and the workspace tell each other
//! (docs/design/shape-compare.md, "The dialogs"): the workspace fills it
//! before the dialog opens, carries out the order the dialog left and puts
//! what was found here, which the dialog takes in `Command::sync`.

use crate::drawing_compare::DrawingComparison;
use crate::shape_compare::Comparison;
use crate::workspace::DocumentId;
use std::sync::Arc;

/// An open part, product or drawing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenDoc {
    pub doc: DocumentId,
    pub name: String,
    /// `part`, `product` or `drawing`.
    pub kind: &'static str,
}

#[derive(Clone, Debug, Default)]
pub struct Bridge {
    pub docs: Vec<OpenDoc>,
    /// The active document, whatever its kind.
    pub active: Option<DocumentId>,
    /// Compare these two, the older first.
    pub order: Option<(DocumentId, DocumentId)>,
    /// What was found, or in words why nothing could be.
    pub result: Option<Result<Arc<Comparison>, String>>,
    /// The same of two drawings.
    pub sheets: Option<Result<Arc<DrawingComparison>, String>>,
}

impl Bridge {
    /// Is a part or a product in front, so that shapes can be drawn?
    pub fn has_view(&self) -> bool {
        let mut shapes = self.docs.iter().filter(|d| d.kind != "drawing");
        shapes.any(|d| Some(d.doc) == self.active)
    }
}
