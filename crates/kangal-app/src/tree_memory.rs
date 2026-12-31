// SPDX-License-Identifier: AGPL-3.0-or-later
//! The branches of the tree that are open, kept from one run to the next
//! (docs/design/interface-customize.md, "Tree"): for each document that has
//! a file, under the place of the file. A document that was never saved has
//! no place and keeps its branches only while it is open.

use super::App;
use kangal_core::doc::FeatureId;
use std::collections::HashSet;

/// The key the preferences keep them under.
const KEY: &str = "tree_branches";
/// The documents remembered; the one used longest ago goes first.
const MOST: usize = 100;

/// The branches of a tree as `App::collapsed` has them.
type Branches = HashSet<Option<FeatureId>>;

#[derive(Default)]
pub(super) struct TreeMemory {
    /// By file, the one used last at the end; `None`: not read yet.
    files: Option<Vec<(String, Branches)>>,
}

fn read(text: &str) -> Vec<(String, Branches)> {
    let stored: Vec<(String, Vec<Option<u64>>)> = serde_json::from_str(text).unwrap_or_default();
    let set = |ids: Vec<Option<u64>>| ids.into_iter().map(|id| id.map(FeatureId)).collect();
    stored.into_iter().map(|(f, ids)| (f, set(ids))).collect()
}

fn write(files: &[(String, Branches)]) -> String {
    let ids = |b: &Branches| {
        let mut ids: Vec<Option<u64>> = b.iter().map(|id| id.map(|f| f.0)).collect();
        ids.sort_unstable();
        ids
    };
    let all: Vec<(&String, Vec<Option<u64>>)> = files.iter().map(|(f, b)| (f, ids(b))).collect();
    serde_json::json!(all).to_string()
}

impl App {
    fn tree_files(&mut self) -> &mut Vec<(String, Branches)> {
        let prefs = &self.prefs;
        let load = || prefs.get(KEY).map(|t| read(&t)).unwrap_or_default();
        self.tree_memory.files.get_or_insert_with(load)
    }

    /// Where the document shown is stored.
    fn shown_file(&self) -> Option<String> {
        let mut documents = self.session.documents().into_iter();
        documents.find(|d| d.active)?.location
    }

    /// The branches the document shown had when it was last open.
    pub(super) fn remembered_branches(&mut self) -> Option<Branches> {
        let file = self.shown_file()?;
        let files = self.tree_files();
        let at = files.iter().find(|(f, _)| *f == file)?;
        Some(at.1.clone())
    }

    /// Keeps the branches of the document shown when they changed.
    pub(super) fn remember_branches(&mut self) {
        let Some(file) = self.shown_file() else {
            return;
        };
        let now = self.collapsed.clone();
        let files = self.tree_files();
        let at = files.iter().position(|(f, _)| *f == file);
        // One with every branch as it comes is not worth a place.
        let as_before = match at {
            Some(i) => files[i].1 == now,
            None => now.is_empty(),
        };
        if as_before {
            return;
        }
        if let Some(i) = at {
            files.remove(i);
        }
        files.push((file, now));
        let over = files.len().saturating_sub(MOST);
        files.drain(..over);
        let text = write(files);
        self.prefs.set(KEY, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branches_read_back_and_a_broken_text_is_none() {
        let set = |ids: &[Option<u64>]| ids.iter().map(|i| i.map(FeatureId)).collect::<Branches>();
        let files = vec![
            ("/a.kpart".to_owned(), set(&[None, Some(u64::MAX), Some(3)])),
            ("/b.kproduct".to_owned(), set(&[])),
        ];
        assert_eq!(read(&write(&files)), files);
        assert_eq!(write(&files), write(&read(&write(&files))));
        assert!(read("{").is_empty());
    }
}
