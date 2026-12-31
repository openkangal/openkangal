// SPDX-License-Identifier: AGPL-3.0-or-later
//! Looking for the documents a product, drawing or analysis points to
//! (docs/design/assembly.md; docs/design/linked-files.md). A path on another
//! computer of a network than the document's own is not looked at when the
//! document is opened, only when the user asks: Update, or Find.

use super::assembly::Finding;
use super::file_management::links_of;
use super::Workspace;
use crate::linked_files::on_another_server;
use crate::product::{self, Link};

impl Workspace {
    /// Asks the front end to find the document of `link` of product `i`
    /// (once, until it was found and closed again).
    pub(super) fn look_for(&mut self, i: usize, link: &Link) {
        let location = self.docs[i].session.location.clone();
        self.look_for_from(location, link);
    }

    /// Asks the front end to find the document of `link`, a link of a
    /// document stored at `location` (a product or a drawing), once.
    pub(super) fn look_for_from(&mut self, location: Option<String>, link: &Link) {
        self.look(location, link, false);
    }

    /// Looks for the document of `link` again, though it was looked for and
    /// not found before: the user asked (Desk > Find).
    pub(super) fn look_again(&mut self, location: Option<String>, link: &Link) {
        self.assembly.not_found.remove(&link.id);
        self.look(location, link, true);
    }

    fn look(&mut self, location: Option<String>, link: &Link, everywhere: bool) {
        let known = |a: &super::assembly::State| {
            a.not_found.contains_key(&link.id) || a.asked.contains(&link.id)
        };
        if known(&self.assembly) {
            return;
        }
        let file = format!("{}.{}", link.name, link.kind.extension());
        let Some(location) = location else {
            // A product never saved has no folder to look in.
            self.assembly.not_found.insert(link.id.clone(), file);
            return;
        };
        let folder = product::folder_of(&location).map(str::to_owned);
        let at = |path: &str| match &folder {
            Some(f) => product::join(f, path),
            None => path.to_owned(),
        };
        let mut candidates: Vec<String> = link.path.iter().map(|p| at(p)).collect();
        let by_name = at(&file);
        if !candidates.contains(&by_name) {
            candidates.push(by_name);
        }
        self.assembly.elsewhere.remove(&link.id);
        if !everywhere {
            let (left, near): (Vec<_>, Vec<_>) =
                (candidates.into_iter()).partition(|c| on_another_server(c, Some(&location)));
            candidates = near;
            if let Some(at) = left.into_iter().next() {
                self.keep_away(&location, link, at);
            }
        }
        self.assembly.asked.insert(link.id.clone());
        self.assembly.finds.push_back(Finding {
            id: link.id.clone(),
            name: link.name.clone(),
            candidates,
            folder,
        });
    }

    /// The document of `link` is not looked for at `at`: the documents at
    /// `location`, which point to it, say so, once.
    fn keep_away(&mut self, location: &str, link: &Link, at: String) {
        for d in &mut self.docs {
            let s = &mut d.session;
            if s.location.as_deref() == Some(location) && !s.cx.knowledge.parts_elsewhere {
                s.cx.knowledge.parts_elsewhere = true;
                s.tell_of_file("note_part_waiting", &at);
            }
        }
        self.assembly.elsewhere.insert(link.id.clone(), at);
    }

    /// Update: the documents the active one points to are looked for where
    /// they were left out.
    pub(super) fn look_elsewhere(&mut self) {
        let Some(i) = self.active.filter(|_| !self.assembly.elsewhere.is_empty()) else {
            return;
        };
        let s = &self.docs[i].session;
        let (location, mut links) = (s.location.clone(), links_of(&s.cx.doc));
        if s.is_product() {
            // Those of the products in it too.
            links.extend(self.light_walk(i).1);
        }
        for link in links {
            if self.assembly.elsewhere.contains_key(&link.id) {
                self.look_again(location.clone(), &link);
            }
        }
        self.docs[i].session.cx.knowledge.parts_elsewhere = false;
    }
}
