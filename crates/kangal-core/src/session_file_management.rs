// SPDX-License-Identifier: AGPL-3.0-or-later
//! File management of one document (docs/design/file-management.md):
//! Save As New Document and the read-only state.

use crate::command::FileRequest;
use crate::session::Session;

impl Session {
    /// File > Save As New Document: Save As, but the file is a new document
    /// (new permanent id, `origin` set to the old one; the "Save as new
    /// document" box). The document takes the new identity at once, because
    /// the front end asks for its text when it stores the file; a cancelled
    /// or failed save puts the old identity back.
    pub(crate) fn save_as_new_document(&mut self) {
        self.take_new_identity();
        self.cx.file_request = Some(FileRequest::Save { location: None });
    }

    /// Gives the document back the identity Save As New Document took away.
    pub(crate) fn restore_identity(&mut self) {
        if let Some(meta) = self.identity_before_copy.take() {
            self.cx.doc.meta = meta;
        }
    }

    /// Makes the document read-only (`Some(reason)`, an i18n key) or
    /// editable again. A running command is cancelled first.
    pub fn set_read_only(&mut self, reason: Option<&'static str>) {
        if reason.is_some() {
            self.cancel();
        }
        self.cx.read_only = reason;
    }

    /// Refuses an edit that is no command (a double click that opens a
    /// definition, a drag in the view) in a read-only document, and says why.
    pub(crate) fn refuses_edit(&mut self) -> bool {
        if let Some(why) = self.cx.read_only {
            self.error = Some(why);
        }
        self.cx.read_only.is_some()
    }

    /// Gives the document a new identity now, until its save is cancelled.
    pub(crate) fn take_new_identity(&mut self) {
        if self.identity_before_copy.is_none() {
            self.identity_before_copy = Some(self.cx.doc.meta.clone());
            self.cx.doc.meta = self.cx.doc.meta.as_copy();
        }
    }

    /// Why the document refuses edits, if it does.
    pub fn read_only(&self) -> Option<&'static str> {
        self.cx.read_only
    }
}
