// SPDX-License-Identifier: AGPL-3.0-or-later
//! A file against the document open from its place (docs/design/workspace.md,
//! "The file is what counts"): the file may have been saved over, by this
//! program or another, since the document was opened. Whoever opens or links
//! by a location gets what is on the disk, never silently the older state.

use super::{same_location, DocumentId, Workspace};
use crate::doc::{Document, Problem};
use crate::product;
use std::hash::{Hash, Hasher};

/// A notice's key and what does not hold together in the file.
pub(super) type Refused = (&'static str, Option<Problem>);

/// What the place of a file has to do with the open documents.
pub(super) enum Place {
    /// No document is open from it.
    Free,
    /// This one is, with the state of the file.
    Open(DocumentId),
    /// This one is; it had no changes of its own and was read again.
    Reread(DocumentId),
    /// Another document was, of this name; it has no file any more.
    TakenOver(String),
}

/// What a file holds by its hash, to know the same state again.
pub(crate) fn file_mark(bytes: &[u8]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

impl Workspace {
    /// Looks at the document open from `location`, of which the file now
    /// holds `text`. The same document in another state is read again; with
    /// changes that are not saved it is refused, nothing of them is lost.
    /// Another document takes the place over ([`Workspace::lose_file`]).
    pub(super) fn place_of(&mut self, text: &str, location: &str) -> Result<Place, Refused> {
        let Some(id) = self.find_location(location) else {
            return Ok(Place::Free);
        };
        let Some(k) = self.index(id) else {
            return Ok(Place::Free);
        };
        let s = &self.docs[k].session;
        if s.read_mark == Some(file_mark(text.as_bytes())) {
            return Ok(Place::Open(id));
        }
        let file = Document::read(text).map_err(|e| (e.key, e.problem))?;
        let other = product::identity_of(text).is_some_and(|(i, _)| i != s.cx.doc.meta.id);
        if other {
            let name = s.cx.doc.state.name.clone();
            self.lose_file(k);
            return Ok(Place::TakenOver(name));
        }
        if s.cx.doc.is_stored_as(&file) {
            return Ok(Place::Open(id));
        }
        if s.cx.doc.is_modified() {
            return Err(("err_file_changed", None));
        }
        let beside = self.computes_beside();
        let s = &mut self.docs[k].session;
        s.compute_beside(beside);
        if !s.opened(text, Some(location.to_owned())) {
            return Err((
                s.notice.take().unwrap_or("err_file_format"),
                s.notice_problem.take(),
            ));
        }
        if s.is_product() {
            self.forget_not_found();
        }
        self.look_for_results(id);
        Ok(Place::Reread(id))
    }

    /// Document `k` has no file any more, another one lies in its place: it
    /// stays open and has to be saved elsewhere.
    pub(super) fn lose_file(&mut self, k: usize) {
        let s = &mut self.docs[k].session;
        s.location = None;
        s.read_mark = None;
        s.cx.doc.mark_unsaved();
    }

    /// Document `id` was stored at `location`: another one open from there
    /// was saved over.
    pub(super) fn saved_over(&mut self, id: DocumentId, location: &str) {
        let over: Vec<usize> = (0..self.docs.len())
            .filter(|&k| self.docs[k].id != id)
            .filter(|&k| {
                let at = self.docs[k].session.location.as_deref();
                at.is_some_and(|a| same_location(a, location))
            })
            .collect();
        for k in over {
            let name = self.docs[k].session.cx.doc.state.name.clone();
            self.lose_file(k);
            self.say_place(&Place::TakenOver(name));
        }
    }

    /// Says in the status line of the active document what became of a place.
    pub(super) fn say_place(&mut self, place: &Place) {
        let note = match place {
            Place::Free | Place::Open(_) => return,
            Place::Reread(id) => {
                let name = self.document(*id).map(|s| s.cx.doc.state.name.clone());
                ("note_file_reread", name.unwrap_or_default())
            }
            Place::TakenOver(name) => ("note_file_taken_over", name.clone()),
        };
        let s = self.holder_mut();
        s.cx.note = Some(note);
        s.take_note();
    }
}
