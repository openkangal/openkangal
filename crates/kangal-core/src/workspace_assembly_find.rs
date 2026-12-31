// SPDX-License-Identifier: AGPL-3.0-or-later
//! Looking for the documents a product points to that are not open
//! (docs/design/assembly.md).

use super::*;

impl Workspace {
    /// The next document to look for, as a request to the front end.
    pub(in crate::workspace) fn take_find_request(&mut self) -> Option<FileRequest> {
        if self.assembly.finding.is_some() {
            return None;
        }
        let Some(f) = self.assembly.finds.pop_front() else {
            // Files may change until the next one is looked for.
            self.assembly.read.take();
            return None;
        };
        // Opened in the meantime (by the user, or by another find).
        if self.index_permanent(&f.id).is_some() {
            self.assembly.asked.remove(&f.id);
            return self.take_find_request();
        }
        let request = FileRequest::Find {
            id: f.id.clone(),
            name: f.name.clone(),
            candidates: f.candidates.clone(),
            folder: f.folder.clone(),
        };
        self.assembly.finding = Some(f);
        Some(request)
    }

    /// Carries out a `FileRequest::Find` with the front end's file access:
    /// `read` gives the text at a location (`None`: cannot be read), `list`
    /// the files in a folder (full locations). Looks the document up
    /// ([`Workspace::look_up_found`]) and opens it, else `find_failed`.
    /// Returns whether it was found.
    pub fn find_with(
        &mut self,
        candidates: &[String],
        folder: Option<&str>,
        read: impl FnMut(&str) -> Option<String>,
        list: impl FnMut(&str) -> Vec<String>,
    ) -> bool {
        match self.look_up_found(candidates, folder, read, list) {
            Some((text, location)) => self.found(&text, location),
            None => {
                self.find_failed();
                false
            }
        }
    }

    /// Opens the document [`Workspace::look_up_found`] found; when it
    /// cannot be opened (not a valid document), the search fails as if it
    /// was not found. Returns whether it opened.
    pub fn found(&mut self, text: &str, location: Option<String>) -> bool {
        if self.offer_found(text, location) {
            return true;
        }
        self.find_failed();
        false
    }

    /// The front end did not find the document looked for: the components
    /// stay, marked, and say where it was looked for.
    pub fn find_failed(&mut self) {
        let Some(f) = self.assembly.finding.take() else {
            return;
        };
        let mut looked = f.candidates.join(", ");
        if let Some(folder) = &f.folder {
            looked = format!("{looked}; {}", folder);
        }
        let several = self.several_of(&f.id);
        if !several.is_empty() {
            let several = several.join(", ");
            looked = format!("{looked}; several files hold it and differ: {several}");
        }
        if let Some(at) = self.assembly.elsewhere.get(&f.id) {
            looked = format!("{looked}; not read: {at}");
        }
        self.assembly.asked.remove(&f.id);
        self.assembly.not_found.insert(f.id, looked);
        self.sync_products();
    }

    /// Where another document lies in the place of the one with permanent id
    /// `id`, which was not found.
    pub(in crate::workspace) fn other_document_of(&self, id: &str) -> Option<String> {
        self.assembly.others.borrow().get(id).cloned()
    }

    /// The files that hold the document with permanent id `id` and differ,
    /// when none of them was taken for that; else empty.
    pub(in crate::workspace) fn several_of(&self, id: &str) -> Vec<String> {
        let all = self.assembly.several.borrow();
        all.get(id).cloned().unwrap_or_default()
    }

    /// Where the document with permanent id `id` was looked for, when it
    /// was not found.
    pub(in crate::workspace) fn not_found_at(&self, id: &str) -> Option<&str> {
        self.assembly.not_found.get(id).map(String::as_str)
    }

    /// Looks again for the documents of the products that were not found
    /// (a product opened again, files copied next to it).
    pub(crate) fn forget_not_found(&mut self) {
        self.assembly.not_found.clear();
    }
}
