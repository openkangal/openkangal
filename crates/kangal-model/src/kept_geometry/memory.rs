// SPDX-License-Identifier: AGPL-3.0-or-later
//! A store in memory: for tests, and for a front end without files.

use super::Store;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The last state of every document by its name, with the name of the
/// state. Clones share what they hold, as a restart would find the files
/// again.
#[derive(Clone, Default)]
pub struct MemoryStore(Arc<Mutex<BTreeMap<String, (String, Vec<u8>)>>>, Beside);

/// The files beside documents, by location.
type Beside = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

impl MemoryStore {
    /// What is held, by document.
    pub fn held(&self) -> MutexGuard<'_, BTreeMap<String, (String, Vec<u8>)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The files beside the documents, by location.
    pub fn beside(&self) -> MutexGuard<'_, BTreeMap<String, Vec<u8>>> {
        self.1.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A store of another computer, to which only the files beside the
    /// documents went along.
    pub fn sent(&self) -> MemoryStore {
        let sent = MemoryStore::default();
        *sent.beside() = self.beside().clone();
        sent
    }
}

impl Store for MemoryStore {
    fn read(&self, document: &str, _variant: &str, largest: u64) -> Option<Vec<u8>> {
        let held = self.held();
        let (_, bytes) = held.get(document)?;
        (bytes.len() as u64 <= largest).then(|| bytes.clone())
    }

    fn write(
        &self,
        document: &str,
        variant: &str,
        bytes: &[u8],
        limit: u64,
    ) -> std::io::Result<()> {
        if bytes.len() as u64 <= limit {
            let state = (variant.to_owned(), bytes.to_owned());
            self.held().insert(document.to_owned(), state);
        }
        Ok(())
    }

    fn read_beside(&self, location: &str, largest: u64) -> Option<Vec<u8>> {
        let beside = self.beside();
        let bytes = beside.get(location)?;
        (bytes.len() as u64 <= largest).then(|| bytes.clone())
    }

    fn write_beside(&self, location: &str, bytes: &[u8]) -> std::io::Result<()> {
        self.beside().insert(location.to_owned(), bytes.to_owned());
        Ok(())
    }

    fn write_at(&self, location: &str, bytes: &[u8]) -> std::io::Result<()> {
        self.write_beside(location, bytes)
    }

    fn remove(&self, document: &str) {
        self.held().remove(document);
    }

    fn clear(&self) {
        self.held().clear();
    }
}
