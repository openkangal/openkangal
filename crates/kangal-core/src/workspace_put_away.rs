// SPDX-License-Identifier: AGPL-3.0-or-later
//! Closing a document another one shows (docs/design/assembly.md, "Save
//! Management"): a part of an open product.

use super::{CloseRefusal, DocumentId, Workspace};

/// What became of a document that was to be closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Closed {
    Gone,
    /// The product of this name shows it: it stays loaded for that one, and
    /// goes with it.
    KeptFor(String),
}

impl Workspace {
    /// Closes document `id` as a person does; one with changes is refused
    /// unless `discard`.
    // A product looks for its parts, so a part closed under it was read from
    // its file again at once, and the view of the whole product made anew: of
    // a product of 36 parts each took 4 s, and none was gone after that. It
    // stays for the product instead. One with changes is read again all the
    // same: that is what throwing them away means.
    pub fn put_away(&mut self, id: DocumentId, discard: bool) -> Result<Closed, CloseRefusal> {
        let i = self.index(id).ok_or(CloseRefusal::Unknown)?;
        let doc = &self.docs[i].session.cx.doc;
        let holder = match doc.is_modified() {
            true => None,
            false => self.shown_by(&doc.meta.id),
        };
        let Some(holder) = holder else {
            return self.close_document(id, discard).map(|()| Closed::Gone);
        };
        self.assembly.loaded.insert(id);
        if self.active_document() == Some(id) {
            self.activate_document(holder);
        }
        let holder = self.document(holder);
        let name = holder.map(|s| s.cx.doc.state.name.clone());
        Ok(Closed::KeptFor(name.unwrap_or_default()))
    }

    /// The open product that shows the document with permanent id `id`, one a
    /// person opened before one that is only there for another product.
    fn shown_by(&self, id: &str) -> Option<DocumentId> {
        let shows = |e: &&super::Entry| {
            e.session.cx.doc.product().is_some_and(|p| {
                p.documents.iter().any(|l| l.id == id) && !p.resting_documents().contains(id)
            })
        };
        let all = self.docs.iter().filter(shows).map(|e| e.id);
        all.min_by_key(|id| self.assembly.loaded.contains(id))
    }
}
