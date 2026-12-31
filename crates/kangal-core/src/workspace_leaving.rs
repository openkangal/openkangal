// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a front end asks of an Exit that is on its way (docs/design/site.md, "The
//! update"): whether its questions still go on, and what was open.

use super::Workspace;

impl Workspace {
    /// Exit was asked for and still asks about documents, or waits for a file
    /// to be stored. False again when the person stops it.
    pub fn is_leaving(&self) -> bool {
        self.exiting.is_some()
    }

    /// The files of the documents the person has open, for a program that goes on
    /// with them. What was loaded for a product comes with it again.
    pub fn open_files(&self) -> Vec<String> {
        let loaded = &self.assembly.loaded;
        let own = self.documents().into_iter();
        let own = own.filter(|d| !loaded.contains(&d.id));
        own.filter_map(|d| d.location).collect()
    }
}
