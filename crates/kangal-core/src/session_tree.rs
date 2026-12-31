// SPDX-License-Identifier: AGPL-3.0-or-later
//! The session's side of the specification tree operations (docs/design/
//! features.md §15): Copy, Cut and Paste, Delete with dependents, and the
//! Parents/Children window. Reorder, Deactivate and Activate are dialog
//! commands (`commands/tree_ops.rs`). Front ends (the window, MCP) only
//! call these.

use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;

/// What the Parents/Children window shows: the feature in the middle, its
/// parents (what it refers to) and its children (what refers to it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParentsChildren {
    pub center: FeatureId,
    pub parents: Vec<FeatureId>,
    pub children: Vec<FeatureId>,
}

impl Session {
    // ---- Copy / Cut / Paste ---------------------------------------------------------

    /// Whether Copy has something to take: features (with the sketches
    /// they consume), or only the solid
    /// of a feature in a geometrical set (an Artisan graph's body), which
    /// Paste Special As Result pastes.
    pub(crate) fn can_copy(&self) -> bool {
        let selected: Vec<FeatureId> = self.cx.selected_features().collect();
        !self.cx.doc.copy_set(&selected).is_empty() || !self.results_of(&selected).is_empty()
    }

    /// What Cut deletes: what Copy takes ([`crate::doc::Document::copy_set`]) with a
    /// copied body standing
    /// for its features.
    pub(crate) fn cuttable(&self) -> Vec<FeatureId> {
        let selected: Vec<FeatureId> = self.cx.selected_features().collect();
        self.cx.doc.cut_set(&selected)
    }

    /// Copy: the selected features go to the clipboard (the workspace's,
    /// carried by the active session), marked with this document.
    pub(crate) fn copy_selection(&mut self) {
        let selected: Vec<FeatureId> = self.cx.selected_features().collect();
        self.cx.clipboard = self.cx.doc.copy(&selected);
        self.cx.clipboard.source = self.serial;
        self.cx.clipboard.results = self.results_of(&selected);
        // The system clipboard gets the names of what was copied: the
        // system then reports Ctrl+V as a paste (it reports nothing on an
        // empty clipboard), and other programs see what was copied; then
        // the clipboard itself, for another OpenKangal window
        // (paste-special.md).
        let names: Vec<&str> = selected
            .iter()
            .filter_map(|&id| self.cx.doc.feature(id))
            .map(|f| f.name.as_str())
            .collect();
        let any = !self.cx.clipboard.is_empty() || !self.cx.clipboard.results.is_empty();
        self.system_clipboard = any.then(|| self.cx.clipboard.to_text(&names.join("\n")));
    }

    /// The results of the bodies `selected` are in (a body is its own), as
    /// built now: what Paste Special As Result pastes. A selected feature
    /// of a geometrical set whose own result is a solid (an Artisan
    /// graph's body) counts as a body: its solid is pasted.
    fn results_of(&self, selected: &[FeatureId]) -> Vec<crate::tree_ops::CopiedResult> {
        let doc = &self.cx.doc;
        // The solid a body (or a feature of a set) shows now.
        let solid_of = |b: FeatureId| -> Option<kangal_kernel::brep::Solid> {
            let built = self
                .cx
                .build
                .shapes
                .iter()
                .find(|s| s.feature == b && !s.solid.faces.is_empty())
                .map(|s| s.solid.clone());
            built.or_else(|| {
                let body = self.cx.build.body(b)?;
                (!body.solid.faces.is_empty()).then(|| body.solid.clone())
            })
        };
        let mut bodies: Vec<FeatureId> = Vec::new();
        for &id in selected {
            // A closed solid only: a surface of a set is no result.
            let own = doc.body_of(id).is_none()
                && !doc.is_body(id)
                && solid_of(id).is_some_and(|s| kangal_kernel::check_solid(&s).is_ok());
            if let Some(b) = doc.body_of(id).or(own.then_some(id)) {
                if !bodies.contains(&b) {
                    bodies.push(b);
                }
            }
        }
        bodies
            .into_iter()
            .filter_map(|b| {
                let solid = solid_of(b)?;
                Some(crate::tree_ops::CopiedResult {
                    name: doc.feature(b)?.name.clone(),
                    feature: b,
                    file: doc.state.name.clone(),
                    solid: crate::import::StoredSolid::of(&solid)?,
                    fill: crate::export::appearance(doc, b).colour,
                })
            })
            .collect()
    }

    /// The text to put on the system clipboard after Copy or Cut, once.
    pub fn take_system_clipboard(&mut self) -> Option<String> {
        self.system_clipboard.take()
    }

    /// The system clipboard's text at a paste (Ctrl+V, Edit > Paste): what
    /// another OpenKangal window copied becomes the clipboard, so the paste
    /// that follows pastes it. Any other text leaves the clipboard as it
    /// is. True when the clipboard changed.
    pub fn offer_system_clipboard(&mut self, text: &str) -> bool {
        let Some(mut clip) = crate::tree_ops::Clipboard::from_text(text) else {
            return false;
        };
        // What this workspace copied itself keeps its source (a paste in
        // the same document keeps its references).
        let mut own = self.cx.clipboard.clone();
        own.source = 0;
        if own == clip {
            return false;
        }
        clip.source = 0;
        self.cx.clipboard = clip;
        true
    }

    /// Paste: copies of the clipboard's features into the body of the
    /// selected object (a body or a feature of one), else the In Work
    /// Object's body; one undo step; the copies are selected (a pasted body
    /// alone, without its features).
    pub(crate) fn paste_clipboard(&mut self) {
        // The container of the selected object (a body, a geometrical set,
        // or a feature of one), else the In Work Object's.
        let body = self
            .cx
            .selection
            .first()
            .and_then(|item| self.cx.container_of_item(item))
            .or_else(|| self.cx.doc.in_work_container());
        let Some(body) = body else { return };
        if self.cx.clipboard.is_empty() {
            return;
        }
        // A geometrical set holds no solid feature (features.md §16);
        // copied bodies are pasted as new bodies wherever the selection is.
        let clip = &self.cx.clipboard;
        let solid = clip.features[..clip.bodies_start()]
            .iter()
            .any(|f| f.kind.is_solid_feature());
        if solid && self.cx.doc.is_set(body) {
            self.give_notice("err_paste_into_set", None);
            return;
        }
        // A sheet, wire or point feature stays in a set (surfaces.md §3).
        let geometry = clip.features[..clip.bodies_start()]
            .iter()
            .any(|f| f.kind.is_geometry_feature());
        if geometry && self.cx.doc.is_body(body) {
            self.give_notice("err_paste_geometry_into_body", None);
            return;
        }
        let clip = self.cx.clipboard.clone();
        self.cx.doc.checkpoint();
        // From another document: its outside references cannot be kept
        // (docs/design/workspace.md).
        let same_document = clip.source == self.serial;
        if !same_document {
            self.cx.note = clip.carry_note(&self.cx.doc);
            self.take_note();
        }
        let ids = self.cx.doc.paste_with(&clip, body, same_document);
        // A pasted body is selected alone, not with its features (a command
        // started next works on the body); loose features are
        // all selected.
        let split = clip.bodies_start();
        let selected: Vec<FeatureId> = if split < ids.len() {
            ids[split..]
                .iter()
                .copied()
                .filter(|&id| {
                    matches!(
                        self.cx.doc.feature(id).map(|f| &f.kind),
                        Some(FeatureKind::Body)
                    )
                })
                .collect()
        } else {
            ids
        };
        self.cx.selection = selected
            .into_iter()
            .map(crate::command::SelItem::Feature)
            .collect();
    }

    /// Delete of the selected features in Part Design: at once when nothing
    /// else depends on them, else the Delete dialog (features.md §15).
    /// Returns false when the dialog was opened (the caller does nothing
    /// more).
    pub(crate) fn delete_features(&mut self) -> bool {
        let targets: Vec<FeatureId> = self
            .cx
            .selected_features()
            .filter(|&id| self.cx.doc.deletable(id))
            .collect();
        if !self.cx.doc.delete_children(&targets).is_empty()
            || !self.cx.doc.delete_kept(&targets).is_empty()
        {
            return false;
        }
        self.cx.doc.checkpoint();
        for id in targets {
            self.cx.doc.delete(id);
        }
        self.cx.selection.clear();
        true
    }

    // ---- Parents/Children ----------------------------------------------------------

    /// The Parents/Children window, while it is open.
    pub fn parents_children(&self) -> Option<ParentsChildren> {
        let center = self.parents_children?;
        self.cx.doc.feature(center)?;
        Some(ParentsChildren {
            center,
            parents: self.cx.doc.parents(center),
            children: self.cx.doc.children(center),
        })
    }

    /// Opens the window on the first selected feature (command
    /// `parents_children`).
    pub(crate) fn open_parents_children(&mut self) {
        if let Some(first) = self.cx.selected_features().next() {
            self.parents_children = Some(first);
        }
    }

    /// Puts `feature` in the middle of the window (a double-click on its
    /// box). False when the window is closed or there is no such feature.
    pub fn parents_children_center(&mut self, feature: FeatureId) -> bool {
        if self.parents_children.is_none() || self.cx.doc.feature(feature).is_none() {
            return false;
        }
        self.parents_children = Some(feature);
        true
    }

    /// Closes the window.
    pub fn parents_children_close(&mut self) {
        self.parents_children = None;
    }
}
