// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finds what of a product is not here while its components are walked
//! (docs/design/assembly.md, "What is not here"): `absent.rs` says what it
//! can be, `Cx::constraints.absent` holds the list for the commands.

use super::super::Workspace;
use super::{Status, Walk};
use crate::absent::{Absent, Why};
use crate::product::{is_context_item, Component, ComponentId};
use crate::session::Session;
use kangal_kernel::brep::BodyKind;

impl Workspace {
    /// Why the document `id`, which is not open, is not here.
    fn why_not_open(&self, id: &str) -> Why {
        match (self.not_found_at(id), self.other_document_of(id)) {
            (None, _) => Why::Searching,
            (Some(_), Some(at)) => Why::OtherDocument(at),
            (Some(_), None) => Why::NoFile,
        }
    }
}

/// What the part `s` holds is short of for a check of its solids.
fn part_lacks(s: &Session) -> Option<Why> {
    if s.waits_for_geometry() {
        return Some(Why::Computing);
    }
    let mut own = (s.cx.build.shapes.iter())
        .filter(|k| !is_context_item(k.feature))
        .peekable();
    let nothing = own.peek().is_none();
    let (mut solid, mut hidden) = (false, false);
    for shape in own {
        if shape.solid.kind() == Some(BodyKind::Solid) || shape.is_mesh() {
            match s.shows_solid(shape.feature) {
                true => solid = true,
                false => hidden = true,
            }
        }
    }
    let failed = s.first_failure();
    if solid {
        return match failed {
            Some(why) => Some(Why::Earlier(Some(why))),
            None => s.needs_update().then_some(Why::Earlier(None)),
        };
    }
    Some(match failed {
        Some(why) => Why::NoBody(Some(why)),
        None if hidden => Why::Hidden,
        None if nothing => Why::NoBody(None),
        None => Why::NoSolid,
    })
}

impl Walk<'_> {
    /// Notes that the component being walked, shown under `component`, is
    /// not here.
    pub(super) fn not_here(&mut self, component: ComponentId, why: Why) {
        self.absent.push(Absent {
            component,
            instance: self.instances.join("\\"),
            why,
        });
    }

    /// The component's document `id` is not open.
    pub(super) fn not_open(&mut self, component: ComponentId, id: &str) {
        self.not_here(component, self.ws.why_not_open(id));
    }

    /// Component `c` is switched off, with all below it: nothing is looked for.
    pub(super) fn rests(&mut self, c: &Component) {
        self.states.push((c.id, Status::Loaded));
        for below in c.children() {
            self.rests(below);
        }
    }

    /// The component contains the product.
    pub(super) fn holds_itself(&mut self, component: ComponentId) {
        self.not_here(component, Why::Cycle);
    }

    /// The component is the part open at place `i`: looked at once, however
    /// many instances there are.
    pub(super) fn look_at_part(&mut self, component: ComponentId, i: usize) {
        let ws = self.ws;
        let why = (self.looked_at.entry(i)).or_insert_with(|| part_lacks(&ws.docs[i].session));
        if let Some(why) = why.clone() {
            self.not_here(component, why);
        }
    }
}
