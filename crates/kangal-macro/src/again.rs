// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plugin's result is made again (docs/design/plugin-results.md, "In
//! place"): the script runs in a copy of the part as it was before the
//! result, and what comes of it takes the place of the old one. The part
//! itself is touched once, at the end, or not at all.

use kangal_core::doc::{Document, FeatureId};
use kangal_core::workspace::Workspace;

pub(crate) struct Again {
    /// The workspace the script works in.
    pub copy: Workspace,
    /// The copy as the script finds it.
    before: Document,
    /// A feature of the result.
    at: FeatureId,
    /// The part the result is in, and its state when the run began.
    document: u64,
    steps: u64,
    depth: usize,
}

impl Again {
    /// `replace`: the user agreed that changes made by hand are lost.
    pub fn new(ws: &Workspace, at: FeatureId, replace: bool) -> Result<Again, String> {
        let doc = &ws.cx.doc;
        let changed = doc.changed_by_hand(at);
        if !replace && !changed.is_empty() {
            let names = changed.join(", ");
            return Err(format!(
                "{names} changed by hand, and nobody agreed to replace that"
            ));
        }
        let before = doc.before_result(at);
        let before = before.ok_or("this feature is of no plugin any more")?;
        let copy = ws.to_try(before);
        Ok(Again {
            // After the first update, which may give features numbers.
            before: copy.cx.doc.without_history(),
            copy,
            at,
            document: ws.serial(),
            steps: doc.steps_taken(),
            depth: doc.undo_depth(),
        })
    }

    /// The part the result is in.
    pub fn document(&self) -> u64 {
        self.document
    }

    /// Is the part as it was when the run began?
    pub fn still_fits(&self, ws: &Workspace) -> bool {
        let doc = &ws.cx.doc;
        ws.serial() == self.document
            && doc.steps_taken() == self.steps
            && doc.undo_depth() == self.depth
    }

    /// The script has ended: its result goes into the part.
    pub fn take_over(&mut self, ws: &mut Workspace) -> Result<(), String> {
        if !self.still_fits(ws) {
            return Err("the part was changed meanwhile".into());
        }
        let made = &self.copy.cx.doc;
        let change = ws.cx.doc.result_change(self.at, &self.before, made)?;
        ws.change_result(&change)?;
        // A file the script offers.
        if let Some(file) = self.copy.cx.file_request.take() {
            ws.cx.file_request = Some(file);
        }
        Ok(())
    }
}
