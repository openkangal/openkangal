// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the computations may take of the computer: threads, and memory for
//! the factors of their equations; and threads that last ([`together`]). One place for the whole program, which
//! every solver, the mesher and the geometry ask; the user sets it in Tools >
//! Options. Results do not depend on the number of threads; the memory
//! decides between a factorisation and an iteration. Design:
//! `docs/design/simulation-core.md`, "Threads and memory".

mod crew;

pub use crew::together;

use std::num::NonZero;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering::Relaxed};
use std::sync::OnceLock;

/// The memory the factors may take unless something else is set, bytes. A
/// program in a browser can have less than 4 GB in all.
pub const USUAL_MEMORY: usize = if cfg!(target_arch = "wasm32") {
    1 << 30
} else {
    gigabytes(6)
};

static THREADS: AtomicUsize = AtomicUsize::new(usize::MAX);
static MEMORY: AtomicUsize = AtomicUsize::new(USUAL_MEMORY);

/// Where large systems that are iterated are solved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Place {
    /// On the graphics card from the size on where that is quicker.
    #[default]
    Automatic,
    /// Always on the processor.
    Processor,
    /// On the graphics card whenever it can.
    Card,
}

static PLACE: AtomicU8 = AtomicU8::new(Place::Automatic as u8);

/// Sets where large systems are solved from now on.
pub fn set_place(place: Place) {
    PLACE.store(place as u8, Relaxed);
}

/// Where large systems are to be solved.
pub fn place() -> Place {
    match PLACE.load(Relaxed) {
        p if p == Place::Processor as u8 => Place::Processor,
        p if p == Place::Card as u8 => Place::Card,
        _ => Place::Automatic,
    }
}

/// `count` GiB in bytes, or as many as can be counted.
pub const fn gigabytes(count: usize) -> usize {
    count.saturating_mul(1 << 30)
}

/// Lets the computations use at most `count` threads from now on, for a
/// computer that is used for other things too; `usize::MAX`: all it has.
pub fn limit_threads(count: usize) {
    THREADS.store(count.max(1), Relaxed);
}

/// Lets the factors of one solution take at most `bytes` from now on.
pub fn limit_memory(bytes: usize) {
    MEMORY.store(bytes, Relaxed);
}

/// The threads a computation may use: at least one, and no more than the
/// computer runs at a time.
pub fn threads() -> usize {
    threads_there().min(THREADS.load(Relaxed))
}

/// The threads the computer runs at a time.
fn threads_there() -> usize {
    static THERE: OnceLock<usize> = OnceLock::new();
    let there = || std::thread::available_parallelism().map_or(1, NonZero::get);
    *THERE.get_or_init(there)
}

/// The bytes the factors of one solution may take.
pub fn memory() -> usize {
    MEMORY.load(Relaxed)
}

/// The threads as set, for a process that computes for this one;
/// `usize::MAX` when there is no limit.
pub fn thread_limit() -> usize {
    THREADS.load(Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One test: the limits are those of the whole program.
    #[test]
    fn what_is_set_is_what_is_used() {
        let all = threads();
        assert!(all >= 1);
        assert_eq!((memory(), thread_limit()), (USUAL_MEMORY, usize::MAX));
        limit_threads(0);
        assert_eq!((threads(), thread_limit()), (1, 1));
        limit_threads(all + 1);
        assert_eq!(threads(), all);
        limit_memory(gigabytes(2));
        assert_eq!(memory(), 2 << 30);
        assert_eq!(gigabytes(usize::MAX), usize::MAX);
    }
}
