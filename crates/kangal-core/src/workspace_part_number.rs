// SPDX-License-Identifier: AGPL-3.0-or-later
//! Part numbers across the documents of the workspace
//! (docs/design/part-number.md): what the tree shows for an instance, the
//! part numbers each document sees in the products it belongs to, the
//! changes product sessions ask for, and the Part Number Conflict panel of
//! Existing Component.

use super::assembly::link_of;
use super::{DocumentId, Workspace};
use crate::part_number::{self, Conflict, Edit, Known, Owner, Resolution};
use crate::product::{Component, ComponentId, Link, LinkKind, Product, Source};
use crate::session::Session;
use std::collections::VecDeque;

/// The id of the panel command (`part_number` of `kangal-commands`).
pub(crate) const PANEL: &str = "asm_part_number_conflict";

/// A document Existing Component holds back until the panel is answered.
struct Pending {
    /// The product document it goes into, and the component of its own.
    product: DocumentId,
    parent: Option<ComponentId>,
    link: Link,
    /// The document already in the product with that part number (Keep).
    existing: Option<Link>,
    conflict: Conflict,
}

#[derive(Default)]
pub(crate) struct State {
    pending: VecDeque<Pending>,
    /// The panel is open on the first pending conflict, in this document.
    shown: Option<DocumentId>,
}

impl Workspace {
    /// What component `c` of `p` is an instance of, by part number: the
    /// open document's own, else what the product recorded.
    pub(crate) fn reference_of(&self, p: &Product, c: &Component) -> String {
        if let Some(k) = self.index_shown(c) {
            return part_number::of(&self.docs[k].session.cx.doc).to_owned();
        }
        p.reference_name(c).to_owned()
    }

    /// The part numbers of document `i` and, for a product, of everything
    /// below it.
    fn known_in(&self, i: usize, out: &mut Vec<Known>, seen: &mut Vec<usize>) {
        if seen.contains(&i) {
            return;
        }
        seen.push(i);
        let doc = &self.docs[i].session.cx.doc;
        push(
            out,
            Owner::Document(doc.meta.id.clone()),
            part_number::of(doc),
        );
        let Some(p) = doc.product() else { return };
        let pid = doc.meta.id.clone();
        for c in p.all() {
            match &c.source {
                Source::Component { name, .. } => {
                    push(out, Owner::Own(pid.clone(), c.id), name);
                }
                Source::Document(id) => match self.index_permanent(id) {
                    Some(k) => self.known_in(k, out, seen),
                    None => {
                        if let Some(l) = p.link(id) {
                            push(out, Owner::Document(id.clone()), l.part_number());
                        }
                    }
                },
            }
        }
    }

    /// The part numbers of each product document's tree (empty for a part).
    fn product_lists(&self) -> Vec<Vec<Known>> {
        (0..self.docs.len())
            .map(|i| {
                let mut list = Vec::new();
                if self.docs[i].session.cx.doc.is_product() {
                    self.known_in(i, &mut list, &mut Vec::new());
                }
                list
            })
            .collect()
    }

    /// The part numbers in use in every product `lists` says document
    /// `k` belongs to (itself included when it is one).
    fn known_from(&self, lists: &[Vec<Known>], k: usize) -> Vec<Known> {
        let me = Owner::Document(self.docs[k].session.cx.doc.meta.id.clone());
        let mut out: Vec<Known> = Vec::new();
        for list in lists {
            if list.iter().any(|x| x.owner == me) {
                for x in list {
                    if !out.contains(x) {
                        out.push(x.clone());
                    }
                }
            }
        }
        out
    }

    /// The part numbers in use in every product document `k` belongs to
    /// (itself included when it is one).
    pub(crate) fn known_for(&self, k: usize) -> Vec<Known> {
        self.known_from(&self.product_lists(), k)
    }

    /// Gives every document the part numbers of the products it belongs
    /// to (what its Properties and Rename check against).
    pub(super) fn share_part_numbers(&mut self) {
        let lists = self.product_lists();
        let known: Vec<Vec<Known>> = (0..self.docs.len())
            .map(|k| self.known_from(&lists, k))
            .collect();
        for (e, list) in self.docs.iter_mut().zip(known) {
            if e.session.cx.constraints.part_numbers != list {
                e.session.cx.constraints.part_numbers = list;
            }
        }
    }

    /// New Part, New Product: the new document's name (its part number)
    /// moves on while a document of the product `j` holds it.
    pub(super) fn untaken(&mut self, j: usize, s: &mut Session, product: bool) {
        let known = self.known_for(j);
        let me = Owner::Document(s.cx.doc.meta.id.clone());
        while part_number::taken(&known, &me, &s.cx.doc.state.name) {
            s.cx.doc.state.name = if product {
                self.products_made += 1;
                format!("Product{}", self.products_made)
            } else {
                self.parts_made += 1;
                format!("Part{}", self.parts_made)
            };
        }
        s.cx.doc.mark_saved();
    }

    /// Existing Component into product `j`: the links whose part number a
    /// document of the product holds already are held back for the panel;
    /// the others are returned to go in.
    pub(super) fn sort_out_conflicts(
        &mut self,
        j: usize,
        parent: Option<ComponentId>,
        links: Vec<Link>,
    ) -> Vec<Link> {
        let mut known = self.known_for(j);
        if known.is_empty() {
            self.known_in(j, &mut known, &mut Vec::new());
        }
        let product = self.docs[j].id;
        let mut ok = Vec::new();
        for link in links {
            let me = Owner::Document(link.id.clone());
            let pn = link.part_number().to_owned();
            let holder = known
                .iter()
                .find(|x| x.owner != me && x.part_number == pn)
                .map(|x| x.owner.clone());
            let Some(existing) = holder else {
                push(&mut known, me, &pn);
                ok.push(link);
                continue;
            };
            let existing_link = match &existing {
                Owner::Document(id) => self.link_to(id),
                Owner::Own(..) => None,
            };
            let conflict = Conflict {
                proposed: part_number::free(&known, &me, &pn),
                part_number: pn,
                inserted: link.id.clone(),
                inserted_name: link.name.clone(),
                existing,
            };
            self.part_numbers.pending.push_back(Pending {
                product,
                parent,
                link,
                existing: existing_link,
                conflict,
            });
        }
        ok
    }

    /// A link to the document with permanent id `id`: from the open
    /// document, else as a product records it.
    fn link_to(&self, id: &str) -> Option<Link> {
        if let Some(k) = self.index_permanent(id) {
            let s = &self.docs[k].session;
            let kind = if s.cx.doc.is_product() {
                LinkKind::Product
            } else {
                LinkKind::Part
            };
            return Some(link_of(s, kind));
        }
        self.docs
            .iter()
            .filter_map(|e| e.session.cx.doc.product())
            .find_map(|p| p.link(id).cloned())
    }

    /// Opens the panel on the first pending conflict, in the active
    /// document.
    pub(super) fn show_conflict(&mut self) {
        if self.part_numbers.shown.is_some() {
            return;
        }
        let Some(first) = self.part_numbers.pending.front() else {
            return;
        };
        let conflict = first.conflict.clone();
        let Some(i) = self.active else { return };
        let s = &mut self.docs[i].session;
        s.cx.constraints.part_number_conflict = Some(conflict);
        if s.run(PANEL) {
            self.part_numbers.shown = Some(self.docs[i].id);
        } else {
            // No panel (no product open): nothing is inserted.
            self.part_numbers.pending.clear();
        }
    }

    /// Between events: the part number changes and the panel's answer the
    /// sessions left, and a panel closed without one (Cancel).
    pub(super) fn apply_part_number_edits(&mut self) {
        let mut edits = Vec::new();
        for (i, e) in self.docs.iter_mut().enumerate() {
            let own = std::mem::take(&mut e.session.cx.constraints.part_number_edits);
            edits.extend(own.into_iter().map(|edit| (i, edit)));
        }
        let mut answered = false;
        for (i, edit) in edits {
            match edit {
                Edit::Set { owner, part_number } => {
                    // Set from another document (a product's tree): undone
                    // there too.
                    let Owner::Document(id) = &owner else {
                        self.set_part_number(&owner, &part_number);
                        continue;
                    };
                    let to = self.index_permanent(id).map(|k| (k, self.depth_of(k)));
                    self.set_part_number(&owner, &part_number);
                    if let Some((k, before)) = to {
                        self.link_steps(i, k, before);
                    }
                }
                Edit::Resolve(r) => {
                    answered = true;
                    self.resolve(r);
                }
            }
        }
        if let Some(doc) = self.part_numbers.shown {
            let open = self
                .index(doc)
                .is_some_and(|i| self.docs[i].session.active_id() == Some(PANEL));
            if !open && !answered {
                self.resolve(Resolution::Cancel);
            }
        }
    }

    /// Gives `owner` the part number (one undo step in its document).
    fn set_part_number(&mut self, owner: &Owner, pn: &str) {
        let pn = pn.trim().to_owned();
        match owner {
            Owner::Document(id) => {
                let Some(k) = self.index_permanent(id) else {
                    return;
                };
                let doc = &mut self.docs[k].session.cx.doc;
                if part_number::of(doc) == pn {
                    return;
                }
                doc.checkpoint();
                doc.state.properties.part_number = Some(pn);
            }
            Owner::Own(pid, c) => {
                let Some(k) = self.index_permanent(pid) else {
                    return;
                };
                let s = &mut self.docs[k].session;
                s.cx.doc.checkpoint();
                if let Some(Source::Component { name, .. }) =
                    s.cx.doc
                        .product_mut()
                        .and_then(|p| p.component_mut(*c))
                        .map(|comp| &mut comp.source)
                {
                    *name = pn;
                }
            }
        }
    }

    /// The panel's answer for the first pending conflict.
    fn resolve(&mut self, r: Resolution) {
        self.part_numbers.shown = None;
        let Some(p) = self.part_numbers.pending.pop_front() else {
            return;
        };
        if let Some(i) = self.index(p.product) {
            self.docs[i].session.cx.constraints.part_number_conflict = None;
        }
        if let Some(i) = self.active {
            self.docs[i].session.cx.constraints.part_number_conflict = None;
        }
        let j = self.index(p.product);
        match (r, j) {
            (Resolution::Rename(new), Some(j)) => {
                let new = new.trim().to_owned();
                let known = self.known_for(j);
                let me = Owner::Document(p.link.id.clone());
                if new.is_empty() || part_number::taken(&known, &me, &new) {
                    // Asked again, with the reason.
                    self.part_numbers.pending.push_front(p);
                    self.show_conflict();
                    self.holder_mut().error = Some("err_part_number_taken");
                    return;
                }
                self.set_part_number(&me, &new);
                let link = self.link_to(&p.link.id).unwrap_or(p.link);
                self.add_instances(j, p.parent, vec![link]);
            }
            (Resolution::Keep, Some(j)) => {
                if let Some(existing) = p.existing {
                    self.add_instances(j, p.parent, vec![existing]);
                }
            }
            _ => {}
        }
        self.unload_unreferenced();
        self.show_conflict();
    }
}

fn push(out: &mut Vec<Known>, owner: Owner, pn: &str) {
    let k = Known {
        owner,
        part_number: pn.to_owned(),
    };
    if !out.contains(&k) {
        out.push(k);
    }
}
