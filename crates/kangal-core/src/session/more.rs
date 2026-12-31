// SPDX-License-Identifier: AGPL-3.0-or-later
//! The More section of a dialog and of a tool's settings (docs/design/
//! options.md, "More"): one rule for all commands. It is closed until the
//! user opens it, stays as the user left it for that command, and opens by
//! itself when the edited feature uses a value in it.

use super::Session;
use crate::command::{split_more, Field, FieldValue};
use crate::options::table::MORE_OPEN;

fn active_box(rows: &[Field]) -> bool {
    rows.iter()
        .any(|f| matches!(f.value, FieldValue::Slot { active: true, .. }))
}

impl Session {
    /// Are the rows under More of the running command shown?
    pub fn more_open(&self) -> bool {
        let Some(cmd) = self.active_command() else {
            return false;
        };
        if let Some(open) = self.more_shown {
            return open;
        }
        // A box waiting for a pick is not hidden either.
        if cmd.refined() || active_box(split_more(&cmd.fields()).1) {
            return true;
        }
        let left = self.cx.memory.more.get(cmd.id()).copied();
        left.unwrap_or_else(|| self.cx.options.flag(&MORE_OPEN))
    }

    /// The user opened or closed More. What is set in it stays; a box in it
    /// that waited for a pick hands over to the first one that is seen.
    pub fn set_more_open(&mut self, open: bool) {
        let Some(id) = self.active_id() else {
            return;
        };
        self.more_shown = Some(open);
        self.cx.memory.more.insert(id, open);
        if open {
            return;
        }
        let rows = self.dialog().unwrap_or_default();
        let (basic, more) = split_more(&rows);
        if !active_box(more) {
            return;
        }
        let first = basic.iter().find_map(|f| match f.value {
            FieldValue::Slot { filled, .. } => Some((f.key, filled)),
            _ => None,
        });
        if let Some((key, filled)) = first {
            let active = true;
            self.set_field(key, FieldValue::Slot { filled, active });
        }
    }
}
