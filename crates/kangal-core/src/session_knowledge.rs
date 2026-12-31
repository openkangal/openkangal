// SPDX-License-Identifier: AGPL-3.0-or-later
//! The session's side of design tables, rules and checks (docs/design/
//! design-table.md §4, §7): comparing the linked table files with the
//! tables, opening the dialogs from the tree and telling the user about
//! violated checks.

use crate::command::{FieldValue, FileState};
use crate::params::table::read_text;
use crate::params::{CheckKind, ParamId};
use crate::session::Session;

impl Session {
    /// The front end read the file linked to table `id` (`None`: it cannot
    /// be read). A file that differs from the table is told to the user.
    pub(crate) fn design_table_file(&mut self, id: ParamId, text: Option<&str>) {
        let Some(t) = self.cx.doc.design_table(id) else {
            return;
        };
        let state = match text.and_then(|t| read_text(t).ok()) {
            Some((columns, rows)) if columns == t.columns && rows == t.rows => FileState::Same,
            Some((columns, rows)) => FileState::Changed(columns, rows),
            None => FileState::Unreadable,
        };
        let asked = t.file.as_deref().is_some_and(|f| self.asked_for(f));
        let name = t.name.clone();
        let told = match state {
            FileState::Same => None,
            FileState::Changed(..) => Some("note_dt_changed"),
            FileState::Unreadable => asked.then_some("note_dt_unreadable"),
        };
        let before = self.cx.knowledge.files.insert(id, state.clone());
        if let Some(key) = told.filter(|_| asked || before != Some(state)) {
            self.tell_of_file(key, &name);
        }
        // An open Design Table dialog says it too.
        self.sync_active();
        self.generation += 1;
    }

    /// Tells the user about a check that became violated (Information and
    /// Warning checks; a Silent one only shows in the tree).
    pub(crate) fn announce_checks(&mut self) {
        let violated: Vec<ParamId> = self
            .cx
            .doc
            .check_results()
            .into_iter()
            .filter(|r| r.1 == Ok(false))
            .map(|r| r.0)
            .collect();
        let new = self.cx.doc.state.parameters.checks.iter().find(|c| {
            c.kind != CheckKind::Silent
                && violated.contains(&c.id)
                && !self.cx.knowledge.violated.contains(&c.id)
        });
        if let Some(c) = new {
            let key = match c.kind {
                CheckKind::Information => "note_check_info",
                _ => "note_check_warning",
            };
            let text = if c.message.is_empty() {
                self.cx.doc.knowledge_text(c.id)
            } else {
                c.message.clone()
            };
            let detail = format!("{}: {text}", c.name);
            self.give_notice_of(key, detail);
        }
        self.cx.knowledge.violated = violated;
    }

    /// Opens the dialog of the design table, rule or check `id` (a
    /// double-click in the tree). Returns whether it opened.
    pub fn edit_knowledge(&mut self, id: ParamId) -> bool {
        let p = &self.cx.doc.state.parameters;
        let (command, list, at) = if let Some(i) = p.tables.iter().position(|t| t.id == id) {
            ("know_design_table", "f_dt_table", i)
        } else if let Some(i) = p.rules.iter().position(|r| r.id == id) {
            ("know_rule", "f_rule_list", i)
        } else if let Some(i) = p.checks.iter().position(|c| c.id == id) {
            ("know_check", "f_check_list", i)
        } else {
            return false;
        };
        if !self.run(command) {
            return false;
        }
        let rows = self
            .dialog()
            .and_then(|f| f.into_iter().find(|f| f.key == list));
        if let Some(FieldValue::List { rows, .. }) = rows.map(|f| f.value) {
            self.set_field(
                list,
                FieldValue::List {
                    rows,
                    selected: Some(at),
                },
            );
        }
        true
    }
}
