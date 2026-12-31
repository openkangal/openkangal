// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the session knows about design tables, files that are followed and checks while it runs
//! (docs/design/design-table.md §4): which linked files were read and which
//! checks were violated last. Nothing here is stored.

use crate::acting;
use crate::params::ParamId;
use std::collections::{BTreeMap, BTreeSet};

/// A table's linked file against the table in the part.
#[derive(Clone, Debug, PartialEq)]
pub enum FileState {
    Same,
    /// The file holds other columns or rows (to synchronise with).
    Changed(Vec<String>, Vec<Vec<String>>),
    /// The file is missing or is no table.
    Unreadable,
}

#[derive(Clone, Debug, Default)]
pub struct KnowledgeState {
    /// Per table with a linked file, as of the last read.
    pub files: BTreeMap<ParamId, FileState>,
    /// The checks that were violated after the last update.
    pub violated: Vec<ParamId>,
    /// The checks of the parts below a product, asked when All Checks opened
    /// (workspace_checks.rs).
    pub below: Vec<crate::params::judged::Judged>,
    /// The files curves from tables follow, by their place, as last read
    /// (`None`: missing or no text; docs/design/table-curve.md).
    pub curve_files: BTreeMap<String, Option<String>>,
    /// The files the user asked for (Update): read next, wherever they lie,
    /// and what they say now is taken over (docs/design/linked-files.md).
    pub asked_files: BTreeSet<String>,
    /// Those of them, and of the files read before, that an agent in the
    /// window of a person asked for or chose: only its own storage reads them,
    /// the window not before the person asks too.
    pub agents_files: BTreeSet<String>,
    /// It was said that a linked file was not read.
    pub told_waiting: bool,
    /// Documents this one points to lie on another computer of a network
    /// and were not looked for there (workspace_elsewhere.rs).
    pub parts_elsewhere: bool,
}

impl KnowledgeState {
    /// Whoever acts now asks for `file`, or chose it. `is_followed`: the window
    /// reads it already, for the person.
    pub fn note_who_asks(&mut self, file: &str, is_followed: bool) {
        if !acting::is_agent_beside_person() {
            self.agents_files.remove(file);
        } else if !is_followed {
            self.agents_files.insert(file.to_owned());
        }
    }

    /// `file` is to be read next.
    pub fn ask(&mut self, file: &str, is_followed: bool) {
        self.note_who_asks(file, is_followed);
        self.asked_files.insert(file.to_owned());
    }
}
