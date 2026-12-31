// SPDX-License-Identifier: AGPL-3.0-or-later
//! A program reads the workspace: every number has a point
//! (`units::reader`, docs/design/mcp.md).

use crate::units::reader::{is_program, program_reads};
use crate::workspace::Workspace;

impl Workspace {
    /// Does `act` for a program. What is written into a dialog or beside a
    /// kept measure already is written again for it, and afterwards for the
    /// person, whose window shows the same.
    pub fn for_program<T>(&mut self, act: impl FnOnce(&mut Workspace) -> T) -> T {
        if is_program() {
            return act(self);
        }
        let had_comma = self.number_format().style.comma;
        let reading = program_reads();
        if had_comma {
            self.write_again();
        }
        let out = act(self);
        drop(reading);
        // The program may have chosen another sign for the person.
        if self.number_format().style.comma {
            self.write_again();
        }
        out
    }

    fn write_again(&mut self) {
        for session in self.sessions_mut() {
            session.refresh_kept_measures();
            session.sync_active();
        }
    }
}
