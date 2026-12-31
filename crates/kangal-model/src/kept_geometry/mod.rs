// SPDX-License-Identifier: AGPL-3.0-or-later
//! The computed results of a part, kept from one run of the program to the
//! next (docs/design/kept-geometry.md): opening a part that was saved up to
//! date takes them instead of computing every feature again.
//!
//! What is kept are entries of the update's cache (`update.rs`) under their
//! content keys, so a result is only ever used for the definition it was
//! made from, or for the very file it was saved with. A file beside the
//! document and a store of the front end hold them; data that is missing or
//! damaged means computing, as without them.
//!
//! - [`file`]: the bytes of one document's results.
//! - [`step`]: the result of one feature; [`names`]: names and failures;
//!   [`graph`]: what an Artisan graph published; [`texture`]: a texture.
//! - [`shapes`]: solids alone, [`laid`]: the plies of a layup, for a computation
//!   in another process.
//! - [`state`]: which saved state of a document they belong to.
//! - [`choice`]: what is worth its room.
//! - [`memory`]: a store without files.
//!
//! When a session reads and writes: `session_kept_geometry.rs` of `kangal-core`.

mod choice;
mod file;
#[cfg(test)]
mod fingerprint_tests;
mod graph;
#[doc(hidden)]
pub mod laid;
mod memory;
mod names;
#[doc(hidden)]
pub mod shapes;
pub mod state;
#[doc(hidden)]
pub mod step;
mod texture;

#[doc(hidden)]
pub use file::of_another_program;
pub use memory::MemoryStore;

use crate::build::Shape;
use crate::doc::FeatureId;
use crate::update::{Key, Step};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, PoisonError};

/// The kernel these results come from: a digest of the sources of every
/// crate and module that takes part in making them (build.rs). Another
/// kernel may make the same feature otherwise: its results are shown as they
/// were saved, and marked as an earlier version's.
pub const FINGERPRINT: &str = env!("KANGAL_KERNEL_FINGERPRINT");

/// See [`KeptGeometry`]: reading a small file takes a few milliseconds.
const WORTH_MS: f64 = 50.0;

const LOG: &str = "kangal_core::kept_geometry";

/// Earlier kernels whose results are those of this one: a release that
/// changed nothing in the geometry it makes names its predecessors here,
/// and their results are not marked.
const COMPATIBLE: &[&str] = &[];

fn is_trusted(fingerprint: &str) -> bool {
    fingerprint == FINGERPRINT || COMPATIBLE.contains(&fingerprint)
}

/// The most bytes the results of one document take of `room`.
fn largest(room: u64) -> u64 {
    room / 4
}

/// Where the results of documents are kept (a folder of the user). Both
/// names are made of hexadecimal digits.
pub trait Store: Send + Sync {
    /// The results of `document` in its state `variant`, else the newest of
    /// that document; nothing of more than `largest` bytes is read.
    fn read(&self, document: &str, variant: &str, largest: u64) -> Option<Vec<u8>>;
    /// Keeps `bytes`, all or nothing, and drops what was used longest ago
    /// beyond `limit` bytes in all.
    fn write(&self, document: &str, variant: &str, bytes: &[u8], limit: u64)
        -> std::io::Result<()>;
    /// The results at `location`, beside the document they are of; nothing
    /// of more than `largest` bytes is read.
    fn read_beside(&self, _location: &str, _largest: u64) -> Option<Vec<u8>> {
        None
    }
    /// Keeps `bytes` at `location`, beside a document stored there, all or
    /// nothing.
    fn write_beside(&self, _location: &str, _bytes: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
    /// Keeps `bytes` in the file `location` of a folder that is there: in a
    /// vault, or in a working folder whose part is about to be written.
    fn write_at(&self, _location: &str, _bytes: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
    /// Drops what is kept of `document`.
    fn remove(&self, document: &str);
    /// Drops everything.
    fn clear(&self);
}

/// Where the results of one document are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// Its name in the store, and that of its state.
    pub document: String,
    pub variant: String,
    /// The file beside the document, if there is to be one.
    pub beside: Option<String>,
    /// The file in the vault, when this state was just put there.
    pub vault: Option<String>,
}

/// The results in `bytes`; why some or all are not used goes into `refused`.
fn decoded(bytes: Vec<u8>, refused: &mut Option<&'static str>) -> Option<Results> {
    let read = file::decode(&bytes);
    let odd = read.as_ref().map_or_else(|why| Some(*why), |r| r.odd);
    if let Some(why) = odd {
        log::info!(target: LOG, "kept geometry is not used: {why}");
        *refused = refused.or(odd);
    }
    read.ok()
}

/// The result of one feature with what it took to compute.
#[derive(Clone)]
pub struct KeptStep {
    pub key: Key,
    pub step: Step,
    pub ms: f64,
    /// The feature it is of, if that is known.
    pub feature: Option<FeatureId>,
    /// It was made by an earlier version of the kernel.
    pub earlier: bool,
}

/// The results of one document, in update order.
#[derive(Clone, Default)]
pub struct Results {
    pub steps: Vec<KeptStep>,
    pub shapes: Vec<(Key, Shape)>,
    /// The saved state they are of ([`state::of_text`]).
    pub state: Option<u64>,
    /// Why results of the file are left out: they do not hold together
    /// (`stored::sound`), and are computed.
    pub odd: Option<&'static str>,
}

/// What [`KeptGeometry::read`] found.
#[derive(Default)]
pub struct Found {
    pub results: Vec<Results>,
    /// Why something is computed that a file was there for.
    pub refused: Option<&'static str>,
}

/// The store shared by the documents of a program. Results are written on a
/// thread of their own, so a save does not wait for them; reading and the
/// end of the program do.
#[derive(Clone)]
pub struct KeptGeometry(Arc<Inner>);

struct Inner {
    store: Arc<dyn Store>,
    /// Results that took less than this to compute, all together, are not
    /// worth a file (milliseconds).
    worth_ms: f64,
    #[cfg(not(target_arch = "wasm32"))]
    writing: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.finish();
    }
}

impl Inner {
    #[cfg(not(target_arch = "wasm32"))]
    fn finish(&self) {
        let mut writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(thread) = writing.take() {
            let _ = thread.join();
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn finish(&self) {}

    #[cfg(not(target_arch = "wasm32"))]
    fn run(&self, work: impl FnOnce() + Send + 'static) {
        let mut writing = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let before = writing.take();
        *writing = std::thread::Builder::new()
            .name("kept geometry".into())
            .spawn(move || {
                if let Some(thread) = before {
                    let _ = thread.join();
                }
                work();
            })
            .ok();
    }

    #[cfg(target_arch = "wasm32")]
    fn run(&self, work: impl FnOnce() + Send + 'static) {
        work();
    }
}

impl KeptGeometry {
    pub fn new(store: impl Store + 'static) -> KeptGeometry {
        KeptGeometry::worth(store, WORTH_MS)
    }

    /// Keeps also what is computed in no time (tests).
    pub fn of_everything(store: impl Store + 'static) -> KeptGeometry {
        KeptGeometry::worth(store, 0.0)
    }

    fn worth(store: impl Store + 'static, worth_ms: f64) -> KeptGeometry {
        KeptGeometry(Arc::new(Inner {
            store: Arc::new(store),
            worth_ms,
            #[cfg(not(target_arch = "wasm32"))]
            writing: Mutex::new(None),
        }))
    }

    /// Waits until everything given to it is written.
    pub fn finish(&self) {
        self.0.finish();
    }

    /// Is it worth writing results that lack in the store and took `ms`?
    pub fn is_worth(&self, ms: f64) -> bool {
        ms > self.0.worth_ms
    }

    /// The kept results of a document, of a store that may take `limit`
    /// bytes: those beside it alone when they are of the state it is in and
    /// `whole`, else also those of the store.
    pub fn read(
        &self,
        place: &Place,
        state: Option<u64>,
        limit: u64,
        whole: impl Fn(&Results) -> bool,
    ) -> Found {
        self.finish();
        let store = &self.0.store;
        let largest = largest(limit);
        let beside = place.beside.as_deref();
        let mut refused = None;
        let beside = beside.and_then(|at| store.read_beside(at, largest));
        let beside = beside.and_then(|bytes| decoded(bytes, &mut refused));
        if beside
            .as_ref()
            .is_some_and(|r| state.is_some() && r.state == state && whole(r))
        {
            return Found {
                results: beside.into_iter().collect(),
                refused: None,
            };
        }
        let kept = store.read(&place.document, &place.variant, largest);
        let kept = kept.and_then(|bytes| decoded(bytes, &mut refused));
        let results: Vec<Results> = beside.into_iter().chain(kept).collect();
        // Where another file has it all, nothing is lost.
        let refused = refused.filter(|_| !results.iter().any(whole));
        Found { results, refused }
    }

    /// Keeps `results` beside the document when `place` names a file there,
    /// and in the store when `store` says so.
    pub fn write(&self, place: Place, store: bool, results: Results, limit: u64) {
        let to = self.0.store.clone();
        self.0.run(move || {
            let largest = usize::try_from(largest(limit)).unwrap_or(usize::MAX);
            let bytes = file::encode(&choice::worth_keeping(results, largest))
                .filter(|bytes| bytes.len() <= largest);
            let Some(bytes) = bytes else {
                return;
            };
            let mut written = Vec::new();
            if let Some(at) = &place.beside {
                written.push(to.write_beside(at, &bytes));
            }
            if let Some(at) = &place.vault {
                written.push(to.write_at(at, &bytes));
            }
            if store {
                written.push(to.write(&place.document, &place.variant, &bytes, limit));
            }
            for e in written.into_iter().filter_map(Result::err) {
                log::info!(target: LOG, "the geometry of a part is not kept: {e}");
            }
        });
    }

    /// Copies the results in the file `from` of a vault to `to`, beside the
    /// working copy of the part; of a store that may take `limit` bytes.
    pub fn copy(&self, from: String, to: String, limit: u64) {
        let store = self.0.store.clone();
        self.0.run(move || {
            let bytes = store.read_beside(&from, largest(limit));
            let copied = bytes.map_or(Ok(()), |bytes| store.write_at(&to, &bytes));
            if let Err(e) = copied {
                log::info!(target: LOG, "the geometry of a part is not handed out: {e}");
            }
        });
    }

    pub fn remove(&self, document: &str) {
        self.finish();
        self.0.store.remove(document);
    }

    pub fn clear(&self) {
        self.finish();
        self.0.store.clear();
    }
}
