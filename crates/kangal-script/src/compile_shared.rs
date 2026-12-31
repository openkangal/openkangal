// SPDX-License-Identifier: AGPL-3.0-or-later
//! Functions of files that several scripts share
//! (docs/design/plugins.md, "Rows and shared files").

use crate::ast::{Function, Script};
use crate::compile::{Compiled, Compiler};

impl Compiler<'_> {
    /// The functions of shared files, from number `first` on: those the
    /// script calls, and those they call. The others may use functions this
    /// host does not have.
    pub fn shared(&mut self, shared: &[(&str, Script)], first: usize) -> Compiled {
        // They see nothing of the script that calls them.
        self.globals = Vec::new();
        let own = shared.iter();
        let all: Vec<(&str, &Function)> = own
            .flat_map(|(file, s)| s.functions.iter().map(move |f| (*file, f)))
            .collect();
        let mut done = vec![false; all.len()];
        let mut next = 0;
        while let Some(&i) = self.called.get(next) {
            next += 1;
            let Some(k) = i.checked_sub(first).filter(|k| !done[*k]) else {
                continue;
            };
            done[k] = true;
            let (file, f) = all[k];
            let start = self.out.ops.len();
            self.out.files.push((start, file.to_owned()));
            self.function(i, f).map_err(|e| e.in_file(file))?;
        }
        Ok(())
    }
}
