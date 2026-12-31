// SPDX-License-Identifier: AGPL-3.0-or-later
//! The session's side of results that are not solids
//! (docs/design/open-bodies.md, "Results in the core"): making them through
//! the core API before their commands exist, and reading them. Front ends only
//! call these.

use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::naming::SubName;
use crate::session::Session;
use kangal_kernel::brep::BodyKind;

impl Session {
    /// Adds an Extract of `elements` (faces, edges or vertices of one
    /// result, all of one kind) to the geometrical set in work, else the
    /// last set, else a new one; one undo step; the Extract is selected.
    ///
    /// Not a user command: the core API (and test hook) that makes a sheet,
    /// wire or point result until the Extract command comes. The journal does
    /// not record it. An element that does not resolve makes the Extract fail
    /// at update like any feature (the tree and `cx.build.errors` say why);
    /// only an empty list is refused here.
    pub fn extract(&mut self, elements: Vec<SubName>) -> Result<FeatureId, &'static str> {
        if elements.is_empty() {
            return Err("err_extract_empty");
        }
        let kind = FeatureKind::Extract(crate::extract::Extract {
            elements: elements.into_iter().map(Reference::Sub).collect(),
            ..Default::default()
        });
        self.cx.doc.checkpoint();
        let id = self.cx.doc.add("Extract", kind);
        self.cx.select_only(id);
        self.refresh();
        Ok(id)
    }

    /// The kind of body `feature`'s result is shown in (a body's solid, an
    /// Extract's sheet, wire or points), if it has one.
    pub fn result_kind(&self, feature: FeatureId) -> Option<BodyKind> {
        self.cx.build.shape(feature)?.solid.kind()
    }
}
