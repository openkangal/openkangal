// SPDX-License-Identifier: AGPL-3.0-or-later
//! Standard Parts in a product (docs/design/standard-parts.md section 6):
//! the documents of the parts asked for, their instances with the
//! constraints that hold them, and the holes made to fit. A part and size
//! has one document, however many instances there are.

use super::assembly::link_of;
use super::Workspace;
use crate::asm_constraint::ElementRef;
use crate::asm_datum::Datum;
use crate::asm_datum::ElementName;
use crate::asm_requests::{Piece, StandardPlace, StandardRequest};
use crate::doc::{DocState, FeatureKind};
use crate::hole_width;
use crate::naming::SubName;
use crate::product::{ComponentId, Link, LinkKind, Placement};
use crate::standard_part::library::{self, Choice};
use crate::standard_part::{self, whole_part, StandardPart};
use std::collections::BTreeMap;

impl Workspace {
    /// Standard Parts asked for in a product session: done here, before
    /// the views are made again (`sync_products`).
    pub(super) fn apply_standard(&mut self) {
        for j in 0..self.docs.len() {
            let live = &mut self.docs[j].session.cx.constraints;
            if let Some(request) = live.standard.take() {
                self.place_standard(j, &request);
            }
        }
    }

    /// Places the parts in product document `j`, as one undo step.
    fn place_standard(&mut self, j: usize, request: &StandardRequest) {
        let mut links: Vec<(&Piece, Link)> = Vec::new();
        for StandardPlace { piece, .. } in &request.parts {
            if links.iter().any(|(p, _)| *p == piece) {
                continue;
            }
            let link = match piece {
                Piece::Standard(choice) => Some(self.standard_link(choice)),
                Piece::Own(part) => self.own_link(part),
            };
            let Some(link) = link else {
                self.docs[j].session.error = Some("err_own_part");
                return;
            };
            links.push((piece, link));
        }
        let left = self.drill(j, &request.drill);
        let s = &mut self.docs[j].session;
        if s.cx.doc.product().is_none() {
            return;
        }
        s.cx.doc.checkpoint();
        let mut last = None;
        for part in &request.parts {
            if let Some((_, link)) = links.iter().find(|(p, _)| **p == part.piece) {
                last = s.place_standard_part(link, part).or(last);
            }
        }
        s.cx.note = Some(if left.is_empty() {
            ("note_stdp_placed", request.parts.len().to_string())
        } else {
            ("note_stdp_not_drilled", left.join(", "))
        });
        s.take_note();
        s.product_edited(last);
    }

    /// The document of the standard part `choice`: one that is open, else a
    /// new one.
    fn standard_link(&mut self, choice: &Choice) -> Link {
        let is_it = |s: &crate::session::Session| {
            whole_part(&s.cx.doc).is_some_and(|(_, p)| p.choice == *choice)
        };
        if let Some(open) = self.docs.iter().find(|e| is_it(&e.session)) {
            return link_of(&open.session, LinkKind::Part);
        }
        let mut s = self.fresh_session();
        standard_part::describe(&mut s.cx.doc.state, None, choice);
        let part = StandardPart::new(choice.clone());
        s.cx.doc
            .add("Standard Part", FeatureKind::StandardPart(Box::new(part)));
        s.refresh();
        s.cx.doc.mark_saved();
        let link = link_of(&s, LinkKind::Part);
        self.insert_inactive(s);
        link
    }

    /// Gives the holes their new diameters in the documents of their
    /// parts, one undo step in each. Returns the names of the components
    /// whose holes keep their size.
    fn drill(&mut self, j: usize, holes: &[(ElementRef, f64)]) -> Vec<String> {
        let mut left: Vec<String> = Vec::new();
        let mut before: BTreeMap<usize, DocState> = BTreeMap::new();
        for (hole, diameter) in holes {
            if self.widen(j, hole, *diameter, &mut before) {
                continue;
            }
            let product = self.docs[j].session.cx.doc.product();
            let c = product.and_then(|p| p.component(hole.component));
            let name = c.map_or(String::new(), |c| c.instance.clone());
            if !left.contains(&name) {
                left.push(name);
            }
        }
        for (k, state) in before {
            let doc = &mut self.docs[k].session.cx.doc;
            if doc.state != state {
                doc.checkpoint_from(state);
            }
        }
        left
    }

    /// `before` keeps every document as it was before its first hole.
    fn widen(
        &mut self,
        j: usize,
        hole: &ElementRef,
        diameter: f64,
        before: &mut BTreeMap<usize, DocState>,
    ) -> bool {
        let product = self.docs[j].session.cx.doc.product();
        let component = product.and_then(|p| p.component(hole.component));
        let document = component.and_then(|c| c.document()).map(str::to_owned);
        let Some(k) = document.and_then(|d| self.index_permanent(&d)) else {
            return false;
        };
        let ElementName::Topology(SubName::Face(face)) = &hole.name else {
            return false;
        };
        let s = &mut self.docs[k].session;
        before.entry(k).or_insert_with(|| s.cx.doc.state.clone());
        hole_width::set(s, face, diameter)
    }
}

impl crate::session::Session {
    /// An instance of `link` below the active product, with what holds it.
    fn place_standard_part(&mut self, link: &Link, part: &StandardPlace) -> Option<ComponentId> {
        let owner = self.cx.constraints.active;
        let p = self.cx.doc.product_mut()?;
        // A short name of its own: the designation is the part number.
        let short = match &part.piece {
            Piece::Standard(choice) => library::short_name(choice),
            Piece::Own(_) => None,
        };
        let name = short.unwrap_or_else(|| link.part_number().to_owned());
        let c = p.insert_named(owner, link.clone(), Placement::IDENTITY, &name)?;
        p.set_world(c, &part.at);
        for hold in &part.holds {
            let own = ElementRef {
                component: c,
                path: Vec::new(),
                name: Datum::axis_of(None, hold.part).into(),
            };
            let id = p.add_constraint(hold.kind, vec![own, hold.on.clone()]);
            if let Some(k) = p.constraint_mut(id) {
                k.owner = owner;
            }
        }
        Some(c)
    }
}
