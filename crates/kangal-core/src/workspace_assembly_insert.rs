// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files and documents put into a product as components
//! (docs/design/assembly.md).

use super::*;

impl Workspace {
    /// Adds instances of `links` below `parent` of product document `j`
    /// at the origin, where new instances go, as one undo
    /// step, and selects the last one.
    pub(in crate::workspace) fn add_instances(
        &mut self,
        j: usize,
        parent: Option<ComponentId>,
        links: Vec<Link>,
    ) {
        if links.is_empty() {
            return;
        }
        let s = &mut self.docs[j].session;
        s.insert_links(crate::asm_journal::ProductStep::Insert {
            parent,
            links,
            at: Vec::new(),
            fix: false,
        });
        self.sync_products();
    }

    /// Does document `k` contain (or is it) the document with permanent id
    /// `target`, through the products it points to?
    fn contains(&self, k: usize, target: &str, seen: &mut Vec<usize>) -> bool {
        let doc = &self.docs[k].session.cx.doc;
        if doc.meta.id == target {
            return true;
        }
        if seen.contains(&k) {
            return false;
        }
        seen.push(k);
        let Some(p) = doc.product() else {
            return false;
        };
        p.documents.iter().any(|l| {
            l.id == target
                || self
                    .index_permanent(&l.id)
                    .is_some_and(|j| self.contains(j, target, seen))
        })
    }

    /// Existing Component: the front end read the chosen files (text and
    /// location). Each part or product becomes an instance in the product
    /// Existing Component was run on, at the origin; a document already
    /// open is used as it is, another one is opened (not made active). A
    /// file that is no document, or a product that holds the product it
    /// would go into, is refused with a notice; the others still go in.
    /// Returns how many instances were added.
    pub fn component_files(&mut self, files: Vec<(String, Option<String>)>) -> usize {
        if let Some(taking) = self.assembly.taking.take().filter(|t| t.waits_for(&files)) {
            return self.take_found(taking, files);
        }
        let waiting = self.placed_target();
        let mut placed = None;
        let (doc, parent) = match (self.assembly.inserting.take(), waiting) {
            (Some(target), _) => target,
            (None, Some((doc, parent, how))) => {
                placed = Some(how);
                (doc, parent)
            }
            // Replace Component waits for its file the same way.
            (None, None) => return self.replace_files(files),
        };
        let Some(j) = self.index(doc) else {
            return 0;
        };
        let mut links = Vec::new();
        let mut refusal: Option<(&'static str, Option<crate::doc::Problem>)> = None;
        for (file, opened) in self.open_new(files) {
            match self.component_file(j, &file.0, file.1, opened) {
                Ok(link) => links.push(link),
                Err(why) => refusal = Some(why),
            }
        }
        let links = self.sort_out_conflicts(j, parent, links);
        let added = links.len();
        // The product they went into stays selected, as for New Part.
        let keep = self
            .active
            .map(|i| (i, self.docs[i].session.cx.selection.clone()));
        let before = self.depth_of(j);
        match placed.filter(|_| !links.is_empty()) {
            Some(how) => {
                let made = self.placed_links(j, parent, links, &how);
                let (links, at) = made.into_iter().unzip();
                let s = &mut self.docs[j].session;
                s.insert_links(crate::asm_journal::ProductStep::Insert {
                    parent,
                    links,
                    at,
                    fix: how.fix,
                });
                self.sync_products();
            }
            None => self.add_instances(j, parent, links),
        }
        if let Some(i) = self.active {
            self.link_steps(i, j, before);
        }
        if let Some((i, selection)) = keep {
            self.docs[i].session.cx.selection = selection;
        }
        if let Some((key, problem)) = refusal {
            let h = self.holder_mut();
            h.give_notice(key, problem);
        }
        self.show_conflict();
        added
    }

    /// A file chosen to go into product document `j` (Existing Component,
    /// Replace Component): the link to its document, opened (not made
    /// active) unless it is open already. A file that is no document, or a
    /// product that holds product `j`, is refused with the notice's key.
    /// `opened`: the document, when it was opened with others already.
    pub(in crate::workspace) fn component_file(
        &mut self,
        j: usize,
        text: &str,
        location: Option<String>,
        opened: Option<Session>,
    ) -> Result<Link, (&'static str, Option<crate::doc::Problem>)> {
        let target = self.docs[j].session.cx.doc.meta.id.clone();
        let format = product::format_of(text);
        let known = matches!(
            format.as_deref(),
            Some(crate::format::FORMAT_NAME) | Some(product::FORMAT_NAME)
        );
        if !known {
            return Err(("err_asm_not_document", None));
        }
        let by_id =
            |w: &Workspace| product::identity_of(text).and_then(|(id, _)| w.index_permanent(&id));
        if by_id(self).is_some_and(|k| self.contains(k, &target, &mut Vec::new())) {
            return Err(("err_asm_cycle", None));
        }
        // The file counts, not what was open from its place before.
        let place = match location.as_deref() {
            Some(l) => self.place_of(text, l)?,
            None => Place::Free,
        };
        self.say_place(&place);
        let open = match place {
            Place::Open(d) | Place::Reread(d) => self.index(d),
            Place::Free | Place::TakenOver(_) => by_id(self),
        };
        if open.is_some() && self.is_other_state(text) {
            let name = product::identity_of(text).map_or_else(String::new, |i| i.1);
            self.tell("note_open_state_used", &name);
        }
        let k = match open {
            Some(k) => k,
            None => {
                let s = match opened {
                    Some(s) => s,
                    None => {
                        let mut s = self.fresh_session();
                        s.compute_beside(self.computes_beside());
                        if !s.opened(text, location) {
                            return Err((s.notice.unwrap_or("err_file_format"), s.notice_problem));
                        }
                        s
                    }
                };
                let id = self.insert_inactive(s);
                self.index(id).expect("just inserted")
            }
        };
        if self.contains(k, &target, &mut Vec::new()) {
            return Err(("err_asm_cycle", None));
        }
        let s = &self.docs[k].session;
        let kind = if s.cx.doc.is_product() {
            LinkKind::Product
        } else {
            LinkKind::Part
        };
        Ok(link_of(s, kind))
    }
}
