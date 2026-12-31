// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a product shows of kept geometry (docs/design/kept-geometry.md,
//! "An earlier version of the program"): whether parts of it are shown as an
//! earlier version made them, and Compute Again for all of them.

use super::Workspace;
use crate::session::Session;
use std::collections::BTreeSet;

impl Workspace {
    /// The open parts the active document shows: itself, or those of the
    /// product and of the products in it; of an analysis or a drawing those
    /// it is of.
    pub(super) fn parts_shown(&self) -> Vec<usize> {
        let mut found = Vec::new();
        let mut seen: BTreeSet<usize> = self.active.into_iter().collect();
        let mut next: Vec<usize> = seen.iter().copied().collect();
        while let Some(i) = next.pop() {
            let doc = &self.docs[i].session.cx.doc;
            if doc.is_part() {
                found.push(i);
            }
            let links = doc.product().into_iter().flat_map(|p| &p.documents);
            let links = links.chain(doc.shown_links());
            let open = links.filter_map(|l| self.index_permanent(&l.id));
            next.extend(open.filter(|j| seen.insert(*j)));
        }
        found.sort_unstable();
        found
    }

    /// Whether what is shown was made, in part, by an earlier version of
    /// the program: a file shows what it was saved with.
    pub fn shows_earlier(&self) -> bool {
        let parts = self.parts_shown();
        parts
            .iter()
            .any(|&i| self.docs[i].session.made_earlier() > 0)
    }

    /// Whether geometry kept with a file shown was not used, because it was
    /// damaged or does not hold together ([`Session::kept_refused`]).
    pub fn shows_refused(&self) -> bool {
        let parts = self.parts_shown();
        parts
            .iter()
            .any(|&i| self.docs[i].session.kept_refused().is_some())
    }

    /// Names of the parts shown for which `is` holds.
    fn parts_that(&self, is: impl Fn(&Session) -> bool) -> Vec<String> {
        let parts = self.parts_shown().into_iter();
        let sessions = parts.map(|i| &self.docs[i].session);
        let found = sessions.filter(|s| is(s));
        found.map(|s| s.cx.doc.state.name.clone()).collect()
    }

    /// The parts shown as an earlier version of the program made them, and
    /// those whose kept geometry was not used.
    pub fn kept_by_part(&self) -> (Vec<String>, Vec<String>) {
        (
            self.parts_that(|s| s.made_earlier() > 0),
            self.parts_that(|s| s.kept_refused().is_some()),
        )
    }

    /// Compute Again of a product: of every part in it. `None` when the
    /// active document is another.
    pub(super) fn compute_product_again(&mut self) -> Option<bool> {
        if !self.active()?.is_product() {
            return None;
        }
        if !self.holder().enabled("compute_again") {
            return Some(false);
        }
        for i in self.parts_shown() {
            // Cancel leaves the parts not reached as they are.
            if crate::progress::cancelled() {
                break;
            }
            let s = &mut self.docs[i].session;
            if s.cx.active_sketch.is_none() {
                s.compute_again();
                s.refresh();
            }
        }
        self.sync_products();
        Some(true)
    }
}
