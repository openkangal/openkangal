// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a vault keeps its text. Keys are slash-separated paths
//! (`vault.json`, `items/<id>.json`, `objects/ab/cdef.json`, `locks/<id>.lock`,
//! `log/2026-12.jsonl`); a folder store maps them to files, the browser store
//! to the origin private file system, [`MemoryStore`] to a map.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

pub trait VaultStore: Send {
    /// The text at `key`; `None` when there is none.
    fn get(&mut self, key: &str) -> Result<Option<String>, String>;
    /// Stores `text` at `key`, replacing what is there.
    fn put(&mut self, key: &str, text: &str) -> Result<(), String>;
    /// Stores `text` at `key` only if nothing is there: false when something
    /// is. This is the one atomic step a lock needs (create-new of a file).
    fn put_new(&mut self, key: &str, text: &str) -> Result<bool, String>;
    /// Removes `key`; nothing happens when there is none.
    fn delete(&mut self, key: &str) -> Result<(), String>;
    /// The keys that start with `prefix`, in order.
    fn list(&mut self, prefix: &str) -> Result<Vec<String>, String>;
    /// Adds `line` and a line break to the text at `key` (the event log).
    fn append(&mut self, key: &str, line: &str) -> Result<(), String>;
    /// The file of `key`, for what is bytes and not text; `None` when
    /// nothing is there, or the store has no files.
    fn file_to_read(&mut self, _key: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    /// The file to write `key` to, its folder made; `None` when it is there
    /// already, or the store has no files.
    fn file_to_write(&mut self, _key: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
}

impl<T: VaultStore + ?Sized> VaultStore for Box<T> {
    fn get(&mut self, key: &str) -> Result<Option<String>, String> {
        (**self).get(key)
    }
    fn put(&mut self, key: &str, text: &str) -> Result<(), String> {
        (**self).put(key, text)
    }
    fn put_new(&mut self, key: &str, text: &str) -> Result<bool, String> {
        (**self).put_new(key, text)
    }
    fn delete(&mut self, key: &str) -> Result<(), String> {
        (**self).delete(key)
    }
    fn list(&mut self, prefix: &str) -> Result<Vec<String>, String> {
        (**self).list(prefix)
    }
    fn append(&mut self, key: &str, line: &str) -> Result<(), String> {
        (**self).append(key, line)
    }
    fn file_to_read(&mut self, key: &str) -> Result<Option<String>, String> {
        (**self).file_to_read(key)
    }
    fn file_to_write(&mut self, key: &str) -> Result<Option<String>, String> {
        (**self).file_to_write(key)
    }
}

/// A vault in memory. Clones share the same map, so two users of one shared
/// folder can be played in a test.
#[derive(Clone, Default, Debug)]
pub struct MemoryStore {
    map: Arc<Mutex<BTreeMap<String, String>>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }
    fn map(&self) -> MutexGuard<'_, BTreeMap<String, String>> {
        self.map.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// The keys held, for tests.
    pub fn keys(&self) -> Vec<String> {
        self.map().keys().cloned().collect()
    }
}

impl VaultStore for MemoryStore {
    fn get(&mut self, key: &str) -> Result<Option<String>, String> {
        Ok(self.map().get(key).cloned())
    }
    fn put(&mut self, key: &str, text: &str) -> Result<(), String> {
        self.map().insert(key.to_owned(), text.to_owned());
        Ok(())
    }
    fn put_new(&mut self, key: &str, text: &str) -> Result<bool, String> {
        let mut map = self.map();
        if map.contains_key(key) {
            return Ok(false);
        }
        map.insert(key.to_owned(), text.to_owned());
        Ok(true)
    }
    fn delete(&mut self, key: &str) -> Result<(), String> {
        self.map().remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &str) -> Result<Vec<String>, String> {
        Ok(self
            .map()
            .keys()
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect())
    }
    fn append(&mut self, key: &str, line: &str) -> Result<(), String> {
        let mut map = self.map();
        let text = map.entry(key.to_owned()).or_default();
        text.push_str(line);
        text.push('\n');
        Ok(())
    }
}
