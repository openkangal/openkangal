// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the drawer Analysis of the Start menu does
//! (docs/design/study-map.md, "From the Start menu"): Study Map, then every
//! kind of study family by family ([`crate::session::Session::study_kinds`],
//! the same rows as the palette of the map). All of them open the one
//! workbench Analysis on its map; a kind also puts such a study there.

use crate::analysis::StudyKind;
use crate::start_rows::start_entry;
use crate::study_map::MapEdit;
use crate::workbench::StartEntry;
use crate::workspace::Workspace;

/// The row of the workbench Analysis: Study Map.
pub fn study_map_entry() -> Option<&'static StartEntry> {
    start_entry("wb_analysis")
}

impl Workspace {
    /// The user chose Study Map: the map of the analysis shown, or of a new
    /// one of the part or product shown. False when it cannot be opened now.
    pub fn start_study_map(&mut self) -> bool {
        if !study_map_entry().is_some_and(|e| self.start(e)) {
            return false;
        }
        if !self.shows_study_map() {
            self.show_study_map();
        }
        true
    }

    /// The user chose a kind of study: it stands on the map, for the user to
    /// connect. A new analysis has this study alone. Why it cannot be, a
    /// text key.
    pub fn start_study(&mut self, kind: StudyKind) -> Result<(), &'static str> {
        let begins = !self.cx.doc.is_analysis();
        if !self.start_study_map() {
            return Err("start_why_new");
        }
        self.add_study(kind)?;
        if begins {
            self.confirm_what_is_analysed();
        }
        Ok(())
    }

    fn add_study(&mut self, kind: StudyKind) -> Result<(), &'static str> {
        let (after, at) = (None, None);
        self.map_edit(&MapEdit::Add { kind, after, at }).map(|_| ())
    }

    /// New Analysis asks what is analysed; the part or product that was
    /// shown is chosen already. The question stays open while there is none.
    fn confirm_what_is_analysed(&mut self) {
        let known = self.cx.doc.analysis().is_some_and(|a| a.document.is_some());
        if self.run("ana_part") && known {
            self.ok();
        }
    }
}
