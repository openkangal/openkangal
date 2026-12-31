// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the document model reads of a running command's context.

use crate::asm_constraint::Live;
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use kangal_kernel::geom::Plane;

/// The part of a command's context (`kangal_core::command::Cx`) that functions
/// of the model read: the document, what it was built to, and which sketch
/// and product are being worked on.
pub trait ModelCx {
    fn doc(&self) -> &Document;
    /// The result of the last update of [`Self::doc`].
    fn build(&self) -> &Build;
    /// The sketch being edited while in the Sketcher.
    fn active_sketch(&self) -> Option<FeatureId>;
    /// A product's constraints as they stand.
    fn constraints(&self) -> &Live;

    /// The plane of a sketch, as of the last update.
    fn sketch_plane(&self, sketch: FeatureId) -> Option<Plane> {
        crate::build::sketch_plane(self.doc(), self.build(), sketch).ok()
    }
}
