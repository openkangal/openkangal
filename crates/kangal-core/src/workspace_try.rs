// SPDX-License-Identifier: AGPL-3.0-or-later
//! A workspace of its own to try something in: a copy of a part, with the
//! user's settings and the results already computed. What is done in it
//! changes nothing outside (docs/design/plugin-results.md, "In place").

use super::Workspace;
use crate::doc::Document;
use crate::journal::Settings;
use crate::session::Session;

impl Workspace {
    /// A workspace with `doc`, a copy of the active part or a changed one,
    /// as its one document.
    pub fn to_try(&self, doc: Document) -> Workspace {
        Workspace::trial_of(self.holder(), doc)
    }

    /// [`Self::to_try`] of the part `here` holds.
    pub fn trial_of(here: &Session, doc: Document) -> Workspace {
        let mut session = Session::new();
        session.lang = here.lang;
        // Without a store: a trial is not kept for the next start.
        session.set_options(here.cx.options.clone());
        session.cx.library = here.cx.library.clone();
        session.update.cache = here.update.cache.for_a_copy();
        Settings::of(here).lend(&mut session);
        session.load(doc);
        let mut ws = Workspace::empty();
        ws.insert(session);
        ws
    }
}
