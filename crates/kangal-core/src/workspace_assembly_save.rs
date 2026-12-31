// SPDX-License-Identifier: AGPL-3.0-or-later
//! Save of a product with the documents it points to, and Save All
//! (docs/design/assembly.md).

use super::super::{DocumentId, Workspace};
use crate::command::FileRequest;
use crate::product;
use std::collections::BTreeSet;

impl Workspace {
    /// Save (or Save As) of product `i`: first the documents it points to
    /// that are new or changed (a new one next to the product, under its
    /// name), then the product with their paths. A product never saved
    /// is asked where first; the rest follows once it is stored.
    pub(super) fn plan_save(&mut self, i: usize, as_new: bool) {
        let id = self.docs[i].id;
        let location = if as_new {
            None
        } else {
            self.docs[i].session.location.clone()
        };
        match location {
            None => {
                self.assembly.saves.push_back((id, None, false));
                self.assembly.first_save = Some(id);
            }
            Some(l) => {
                self.queue_documents(i, &l);
                self.assembly.saves.push_back((id, Some(l), false));
            }
        }
    }

    /// File > Save All: every open document with unsaved changes is stored
    /// where it was opened from or last saved. A
    /// product saves with the documents below it (new ones go next to it,
    /// as its Save does); a document that was never saved and that no
    /// product takes along is left alone and named in the status bar (Save
    /// As stores it). Every document is stored once.
    pub(in crate::workspace) fn save_all(&mut self) {
        let before = self.assembly.saves.len();
        // Products first: they take their new documents along.
        for i in 0..self.docs.len() {
            let s = &self.docs[i].session;
            if !s.cx.doc.is_product() || s.location.is_none() {
                continue;
            }
            let mut below = Vec::new();
            self.unsaved_below(i, &mut vec![i], &mut below);
            if s.cx.doc.is_modified() || !below.is_empty() {
                self.plan_save(i, false);
            }
        }
        let mut left = Vec::new();
        for i in 0..self.docs.len() {
            let e = &self.docs[i];
            let queued = self.assembly.saves.iter().any(|q| q.0 == e.id);
            if queued || !e.session.cx.doc.is_modified() {
                continue;
            }
            match e.session.location.clone() {
                Some(l) => {
                    self.update_shown_paths(i, &l);
                    self.assembly
                        .saves
                        .push_back((self.docs[i].id, Some(l), false));
                }
                None => left.push(e.session.cx.doc.state.name.clone()),
            }
        }
        // Once each, at its first place in the queue.
        let mut seen = BTreeSet::new();
        let tail: Vec<_> = self.assembly.saves.drain(before..).collect();
        for q in tail {
            if seen.insert(q.0) {
                self.assembly.saves.push_back(q);
            }
        }
        let note = match (self.assembly.saves.len() > before, left.is_empty()) {
            (_, false) => Some(("note_save_all_unsaved", left.join(", "))),
            (false, true) => Some(("note_save_all_nothing", String::new())),
            (true, true) => None,
        };
        if let Some(i) = self.active {
            let s = &mut self.docs[i].session;
            s.cx.note = note;
            s.take_note();
        }
    }

    /// Queues the saves of the documents product `i` (stored at
    /// `location`) points to that are new or changed, deepest first.
    /// Returns how many.
    fn queue_documents(&mut self, i: usize, location: &str) -> usize {
        let mut order = Vec::new();
        self.unsaved_below(i, &mut vec![i], &mut order);
        let folder = product::folder_of(location).map(str::to_owned);
        let n = order.len();
        for k in order {
            let s = &self.docs[k].session;
            let new = s.location.is_none();
            let at = s.location.clone().unwrap_or_else(|| {
                let file = format!(
                    "{}.{}",
                    s.cx.doc.state.name,
                    if s.cx.doc.is_product() {
                        product::EXTENSION
                    } else {
                        crate::format::EXTENSION
                    }
                );
                match &folder {
                    Some(f) => product::join(f, &file),
                    None => file,
                }
            });
            self.assembly
                .saves
                .push_back((self.docs[k].id, Some(at), new));
        }
        n
    }

    fn unsaved_below(&self, i: usize, seen: &mut Vec<usize>, out: &mut Vec<usize>) {
        let Some(p) = self.docs[i].session.cx.doc.product() else {
            return;
        };
        for l in &p.documents {
            let Some(k) = self.index_permanent(&l.id) else {
                continue;
            };
            if seen.contains(&k) {
                continue;
            }
            seen.push(k);
            self.unsaved_below(k, seen, out);
            let s = &self.docs[k].session;
            if s.location.is_none() || s.cx.doc.is_modified() {
                out.push(k);
            }
        }
    }

    /// Writes into product `i` where each document it points to is,
    /// relative to `location` (the product's file), and what is known of it
    /// (workspace_unloaded.rs). True when one of them changed.
    pub(in crate::workspace) fn update_paths(&mut self, i: usize, location: &str) -> bool {
        let folder = product::folder_of(location).map(str::to_owned);
        type Found = (String, String, Option<String>, Option<String>);
        let found: Vec<Found> = self.docs[i]
            .session
            .cx
            .doc
            .product()
            .map(|p| {
                p.documents
                    .iter()
                    .filter_map(|l| {
                        let s = &self.docs[self.index_permanent(&l.id)?].session;
                        let at = s.location.as_deref()?;
                        // Relative to the product's folder; the location itself
                        // when there is no relative path (another drive).
                        let path = match &folder {
                            Some(f) => product::relative(f, at).unwrap_or_else(|| at.to_owned()),
                            None => at.to_owned(),
                        };
                        let name = s.cx.doc.state.name.clone();
                        let pn = crate::part_number::of(&s.cx.doc);
                        let pn = (pn != name).then(|| pn.to_owned());
                        Some((l.id.clone(), name, pn, Some(path)))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let Some(p) = self.docs[i].session.cx.doc.product_mut() else {
            return false;
        };
        let mut changed = false;
        for (id, name, part_number, path) in found {
            if let Some(l) = p.documents.iter_mut().find(|l| l.id == id) {
                if l.path != path || l.name != name || l.part_number != part_number {
                    l.path = path;
                    l.name = name;
                    l.part_number = part_number;
                    changed = true;
                }
            }
        }
        self.write_cards(i) || changed
    }

    /// The next queued save, as a request to the front end.
    pub(in crate::workspace) fn take_assembly_request(&mut self) -> Option<FileRequest> {
        if self.assembly.saving.is_some() {
            return None;
        }
        while let Some((doc, location, new)) = self.assembly.saves.pop_front() {
            let Some(i) = self.index(doc) else { continue };
            if let Some(l) = &location {
                if self.docs[i].session.cx.doc.is_product() {
                    self.update_paths(i, l);
                }
            }
            self.assembly.saving = Some(doc);
            self.file_doc = Some(doc);
            // A new document never replaces a file that is already there
            // (a part of the same name, another product's new part).
            return Some(match (location, new) {
                (Some(location), true) => FileRequest::SaveNew { location },
                (location, _) => FileRequest::Save { location },
            });
        }
        None
    }

    /// Document `id` was stored at `location`: the save chain goes on.
    pub(in crate::workspace) fn saved_in_assembly(&mut self, id: DocumentId, location: &str) {
        if self.assembly.saving == Some(id) {
            self.assembly.saving = None;
        }
        if self.assembly.first_save == Some(id) {
            self.assembly.first_save = None;
            let Some(i) = self.index(id) else { return };
            let n = self.queue_documents(i, location);
            if n > 0 || self.update_paths(i, location) {
                self.assembly
                    .saves
                    .push_back((id, Some(location.to_owned()), false));
            }
        }
    }
}
