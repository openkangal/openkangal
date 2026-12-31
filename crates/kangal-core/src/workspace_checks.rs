// SPDX-License-Identifier: AGPL-3.0-or-later
//! The checks of all parts of a product for the dialog All Checks
//! (docs/design/check-list.md): a product knows only the ids of its parts, the
//! workspace has their documents.

use super::Workspace;

/// The command that opens the dialog.
const COMMAND: &str = "know_all_checks";

impl Workspace {
    /// Asks the checks of what is below the document in front before command
    /// `id` opens, if it is the one that lists them.
    pub(super) fn feed_checks(&mut self, id: &str) {
        let Some(i) = self.active.filter(|_| id == COMMAND) else {
            return;
        };
        // The document in front asks its own again whenever it changes.
        let below = self.designs_below(i);
        let below = below.iter().skip(1).flat_map(|d| d.judged_checks());
        self.docs[i].session.cx.knowledge.below = below.collect();
    }
}
