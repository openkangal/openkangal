// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several steps as one undo step: the run of a macro (docs/design/macros.md).
//! Both ends are steps of the journal, so that a recovery after a crash comes
//! to the same undo history.

use crate::journal::Step;
use crate::session::Session;

impl Session {
    /// What is done from now on, up to [`Self::group_end`], is one undo step.
    /// A group within a group is part of the outer one.
    pub fn group_start(&mut self) {
        if self.undo_group.is_some() {
            return;
        }
        let _rec = self.rec(|_| Some(Step::GroupStart));
        self.undo_group = Some(self.cx.doc.undo_depth());
        self.group_from = Some(crate::plugin_result::FromIds::now(&self.cx.doc));
    }

    /// Ends the group. Nothing happens when none is open.
    pub fn group_end(&mut self) {
        self.group_from = None;
        let Some(depth) = self.undo_group.take() else {
            return;
        };
        let _rec = self.rec(|_| Some(Step::GroupEnd));
        if self.cx.doc.undo_depth() > depth {
            self.cx.doc.fold_undo_since(depth);
        }
    }

    /// After a step: an Undo in the group went back to before it began, so
    /// it begins there.
    pub(crate) fn group_follows(&mut self) {
        let depth = self.cx.doc.undo_depth();
        if let Some(begun) = &mut self.undo_group {
            *begun = depth.min(*begun);
        }
    }

    /// The undo depth at which the open group began.
    pub fn undo_group_start(&self) -> Option<usize> {
        self.undo_group
    }

    /// Is a group open?
    pub fn in_group(&self) -> bool {
        self.undo_group.is_some()
    }
}
