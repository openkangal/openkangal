// SPDX-License-Identifier: AGPL-3.0-or-later
//! The computed geometry of parts goes into the vault with them and comes
//! out with them (docs/design/kept-geometry.md, "In a vault"): a part of the
//! vault shows the shape it was saved with, on every computer.

use super::*;
use crate::kept_geometry::state;
use crate::options::table::{KEEP_BESIDE, KEEP_GEOMETRY, KEEP_GEOMETRY_ROOM};

/// The content hash the vault stamped into `text`.
fn stamped_hash(text: &str) -> Option<String> {
    let file: serde_json::Value = serde_json::from_str(text).ok()?;
    let hash = file.get("revision")?.get("content_hash")?.as_str()?;
    Some(hash.to_owned())
}

impl Workspace {
    /// The file in the vault for the geometry of the part in `text`, as the
    /// vault holds it: to be written when there is none yet, or to be read.
    fn vault_geometry_file(&mut self, text: &str, writing: bool) -> Option<String> {
        let hash = stamped_hash(text)?;
        let found = self.vault.vault.as_mut()?.geometry_file(&hash, writing);
        // Without it the part is computed; the order is carried out.
        found.unwrap_or_else(|e| {
            log::info!(target: "kangal_core::kept_geometry", "no geometry in the vault: {e}");
            None
        })
    }

    /// The part `i` is about to be stored as `text`, which the vault took:
    /// its results go there too.
    pub(super) fn geometry_to_vault(&mut self, i: usize, text: &str) {
        let part = self.docs[i].session.cx.doc.is_part();
        // The options are those of the active document; the others take them
        // when they are activated, or here.
        let options = self.holder().cx.options.clone();
        if !part || !options.flag(&KEEP_GEOMETRY) || !options.flag(&KEEP_BESIDE) {
            return;
        }
        let file = self.vault_geometry_file(text, true);
        let s = &mut self.docs[i].session;
        s.cx.options = options;
        s.vaulted(text, file);
    }

    /// Writes `text`, which the vault hands out, as the working file `path`,
    /// with the geometry the vault has of it.
    pub(super) fn hand_out(&mut self, path: &str, text: &str) {
        self.vault.writes.push((path.to_owned(), text.to_owned()));
        let options = &self.holder().cx.options;
        let on = options.flag(&KEEP_GEOMETRY) && options.flag(&KEEP_BESIDE);
        let room = (options.whole(&KEEP_GEOMETRY_ROOM).max(0) as u64) << 20;
        let part = path.ends_with(&format!(".{}", crate::format::EXTENSION));
        let Some(store) = self.kept_geometry.clone().filter(|_| on && part) else {
            return;
        };
        if let Some(from) = self.vault_geometry_file(text, false) {
            store.copy(from, state::beside(path), room);
        }
    }
}
