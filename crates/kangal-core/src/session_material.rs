// SPDX-License-Identifier: AGPL-3.0-or-later
//! The user's material library in a session, and the Material rows of the
//! tree (docs/design/materials.md).

use crate::command::LibraryFile;
use crate::file_version::other_version;
use crate::material::{Library, Target};
use crate::session::Session;

impl Session {
    /// Takes the user's material library as the front end stored it.
    pub fn set_material_library(&mut self, library: Library) {
        self.cx.library = library;
        self.cx.library.changed = false;
    }

    /// The material library to store, once, after a material was added or
    /// removed (New Material, or an agent).
    pub fn take_material_library_change(&mut self) -> Option<Library> {
        std::mem::take(&mut self.cx.library.changed).then(|| self.cx.library.clone())
    }

    /// What to write of `files`, `(location, text)`: not over a file somebody
    /// else changed since it was read, nor one that another version of the
    /// program made. Its changes are kept here then, and the user is told.
    pub fn libraries_to_write(
        &mut self,
        files: Vec<LibraryFile>,
        mut read: impl FnMut(&str) -> Option<String>,
    ) -> Vec<(String, String)> {
        let of = |text: &str| kangal_matdata::Library::from_json(text).ok().map(|r| r.0);
        let mut out = Vec::new();
        for f in files {
            let there = read(&f.location);
            let other = there
                .as_ref()
                .and_then(|text| other_version(&f.location, text.as_bytes()));
            if let Some(other) = other {
                self.cx.library.mark_unwritten(&f.location, true);
                let why = format!("{}: {}", f.location, other.refusal());
                self.give_notice_of("note_library_version", why);
                continue;
            }
            // One that is gone, or no library any more, is written again.
            let now = there.and_then(|text| of(&text));
            let changed = now.is_some_and(|now| Some(now) != of(&f.was));
            self.cx.library.mark_unwritten(&f.location, changed);
            if changed {
                self.give_notice("note_library_changed", None);
            } else {
                out.push((f.location, f.text));
            }
        }
        out
    }

    /// A double-click on a Material node of the tree: Apply Material on
    /// its part or body.
    pub fn edit_material(&mut self, target: Target) {
        self.click_empty();
        if let Target::Body(body) = target {
            self.click(body, false);
        }
        self.run("apply_material");
    }
}
