// SPDX-License-Identifier: AGPL-3.0-or-later
//! The undo and redo history of a document and its saved state.

use super::{DocState, Document, UNDO_LIMIT};
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many steps are kept, of the options (Options > General): one for the
/// whole program, for documents opened later too.
static KEPT: AtomicUsize = AtomicUsize::new(UNDO_LIMIT);

/// Keeps `steps` undo steps from the next change on.
pub fn set_undo_steps(steps: usize) {
    KEPT.store(steps.max(1), Ordering::Relaxed);
}

impl Document {
    /// Call before every modification: makes the current state undoable.
    pub fn checkpoint(&mut self) {
        self.checkpoint_from(self.state.clone());
    }

    /// Makes `before`, a state the document was in before a change already
    /// made, the undo step of that change.
    pub fn checkpoint_from(&mut self, before: DocState) {
        self.undo.push(before);
        self.redo.clear();
        self.steps_taken += 1;
        self.keep_undo_limit();
    }

    /// Drops the oldest undo steps beyond the number kept ([`UNDO_LIMIT`]
    /// unless the options say otherwise).
    fn keep_undo_limit(&mut self) {
        let over = self.undo.len().saturating_sub(KEPT.load(Ordering::Relaxed));
        if over > 0 {
            self.undo.drain(..over);
            self.dropped += over;
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// How many undo steps were taken and not undone: the steps there are
    /// and the oldest ones dropped beyond [`UNDO_LIMIT`]. A depth taken
    /// earlier names the same step later.
    pub fn undo_depth(&self) -> usize {
        self.dropped + self.undo.len()
    }

    /// How many undo steps were ever taken, undone or not: a change of it
    /// says that what could be redone no longer can.
    pub fn steps_taken(&self) -> u64 {
        self.steps_taken
    }

    /// How many undo steps can be undone now (at most [`UNDO_LIMIT`]).
    pub fn undo_steps(&self) -> usize {
        self.undo.len()
    }

    /// Makes every undo step taken since the depth was `depth` one step:
    /// the next Undo goes back to the state of then (a command that edited
    /// a sketch of its own in the middle of its dialog, session_park.rs).
    /// When that step was dropped, the oldest one kept stands for it.
    pub fn fold_undo_since(&mut self, depth: usize) {
        let at = depth.saturating_sub(self.dropped);
        self.undo.truncate(at + 1);
    }

    /// Drops the last undo step when it changed nothing: what comes back
    /// with it is what there is (OK in a definition left as it was).
    pub fn drop_empty_step(&mut self) {
        if self.undo.last() == Some(&self.state) {
            self.undo.pop();
        }
    }

    /// Goes back to the state of when the undo depth was `depth`, dropping
    /// every step taken since and the redo list: the work never happened
    /// (Cancel of such a command). Nothing happens when no step was taken.
    /// When that state was dropped, it goes back as far as it can: to the
    /// oldest state kept.
    #[doc(hidden)]
    pub fn roll_back_to(&mut self, depth: usize) {
        if self.undo_depth() <= depth || self.undo.is_empty() {
            return;
        }
        let at = depth.saturating_sub(self.dropped);
        let name = std::mem::take(&mut self.state.name);
        self.state = self.undo[at].clone();
        self.state.name = name;
        self.undo.truncate(at);
        self.redo.clear();
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        // The document's name (Save As) is not part of the history.
        let name = self.state.name.clone();
        let mut now = std::mem::replace(&mut self.state, prev);
        self.state.name = name;
        now.name = self.state.name.clone();
        self.redo.push(now);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        let name = self.state.name.clone();
        let mut now = std::mem::replace(&mut self.state, next);
        self.state.name = name;
        now.name = self.state.name.clone();
        self.undo.push(now);
        true
    }

    /// Has the document changed since it was last saved, loaded or created?
    pub fn is_modified(&self) -> bool {
        self.state != self.clean
    }

    /// Was this document last stored, loaded or created with the content
    /// `file` has? Its name is that of the file, wherever the content is.
    pub fn is_stored_as(&self, file: &Document) -> bool {
        let mut stored = file.state.clone();
        stored.name.clone_from(&self.clean.name);
        stored == self.clean
    }

    pub fn mark_saved(&mut self) {
        self.clean = self.state.clone();
    }

    /// Makes the document count as changed since it was stored, though its
    /// content did not change (a document made by New From has no file yet).
    pub fn mark_unsaved(&mut self) {
        self.clean.name.push('*');
    }

    /// Forgets the undo and redo history: the state now is where the history
    /// starts (a document recovered after a crash, docs/design/recovery.md).
    pub fn clear_history(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.dropped = 0;
    }

    /// Makes the document count as changed even if it equals the stored one
    /// (a recovered document must be saved by the user). The next
    /// `mark_saved` ends it.
    pub fn force_modified(&mut self) {
        if !self.is_modified() {
            self.clean.name.push('\u{1}');
        }
    }
}
