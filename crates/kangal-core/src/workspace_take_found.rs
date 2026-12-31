// SPDX-License-Identifier: AGPL-3.0-or-later
//! Take the Document Found (docs/design/assembly.md, "Finding the
//! documents"): components whose file holds another document than the one
//! they were made with take that one, without the file being chosen. The
//! front end reads the files (`FileRequest::ReadComponents`) and hands them
//! over like those of Replace Component.

use super::{DocumentId, Workspace};
use crate::absent::Why;
use crate::command::FileRequest;
use crate::product::ComponentId;
use crate::session::Session;

/// Components that wait for the files found in the place of theirs.
pub(super) struct Taking {
    /// The product they are in.
    product: DocumentId,
    /// Where each file lies, with every component of the document it stands
    /// in for.
    files: Vec<(String, Vec<ComponentId>)>,
}

impl Taking {
    /// Are `files` those asked for, or what was left of them?
    pub(super) fn waits_for(&self, files: &[(String, Option<String>)]) -> bool {
        let asked = |l: &String| self.files.iter().any(|f| f.0 == *l);
        files.iter().all(|f| f.1.as_ref().is_some_and(asked))
    }
}

impl Session {
    /// Does another document lie in the place of one of the product's, or of
    /// one below it?
    pub(crate) fn has_found_others(&self) -> bool {
        let mut absent = self.cx.constraints.absent.iter();
        absent.any(|a| matches!(a.why, Why::OtherDocument(_)))
    }
}

impl Workspace {
    /// `asm_take_found` in product document `j`: asks for the files that lie
    /// in the place of the documents of the selected components, or of all
    /// of the product's own when none of these is selected. False, with the
    /// reason, when there is none.
    pub(super) fn ask_for_found(&mut self, j: usize) -> bool {
        let selected = self.selected_components();
        let s = &self.docs[j].session;
        let Some(p) = s.cx.doc.product() else {
            return false;
        };
        let mut by_document: Vec<(&str, String, Vec<ComponentId>)> = Vec::new();
        for c in p.all() {
            let Some(id) = c.document() else { continue };
            if let Some(known) = by_document.iter_mut().find(|d| d.0 == id) {
                known.2.push(c.id);
            } else if self.index_permanent(id).is_none() {
                let other = self.other_document_of(id);
                by_document.extend(other.map(|at| (id, at, vec![c.id])));
            }
        }
        let chosen =
            |d: &(&str, String, Vec<ComponentId>)| d.2.iter().any(|c| selected.contains(c));
        let some = by_document.iter().any(chosen);
        let files: Vec<_> = (by_document.into_iter())
            .filter(|d| !some || chosen(d))
            .map(|(_, at, components)| (at, components))
            .collect();
        let product = self.docs[j].id;
        let s = &mut self.docs[j].session;
        if files.is_empty() {
            s.error = Some("err_asm_take_below");
            return false;
        }
        let locations = files.iter().map(|f| f.0.clone()).collect();
        s.cx.file_request = Some(FileRequest::ReadComponents { locations });
        self.assembly.taking = Some(Taking { product, files });
        true
    }

    /// The front end read `files` for [`Workspace::ask_for_found`]: each
    /// goes in the place of its components, one undo step for each. Returns
    /// how many components were replaced; a file that is gone or cannot be
    /// taken is told.
    pub(super) fn take_found(
        &mut self,
        taking: Taking,
        files: Vec<(String, Option<String>)>,
    ) -> usize {
        let Some(j) = self.index(taking.product) else {
            return 0;
        };
        let (mut replaced, mut broken) = (0, Vec::new());
        let mut refusal = None;
        for (at, components) in taking.files {
            let read = files.iter().find(|f| f.1.as_deref() == Some(at.as_str()));
            let Some((text, location)) = read else {
                refusal = Some(("err_asm_take_gone", None));
                continue;
            };
            match self.component_file(j, text, location.clone(), None) {
                Ok(link) => {
                    if let Some((n, lost)) = self.put_in_place(j, &components, link) {
                        replaced += n;
                        broken.extend(lost);
                    }
                }
                Err(why) => refusal = Some(why),
            }
        }
        if replaced > 0 {
            self.say_replaced(j, replaced, &broken);
        }
        if let Some((key, problem)) = refusal {
            let h = self.holder_mut();
            h.give_notice(key, problem);
        }
        replaced
    }
}
