// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much the tries of one mesh have worked, and where they stand.
//!
//! Work is counted where the mesher asks for Cancel: every long loop does,
//! after a few milliseconds each time. A count and not a clock, so that a
//! part has the same mesh, or the same failure, on a slow or busy computer.
//! What the stages took is measured beside it, and only told.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use crate::mesher::{now, since};
use std::time::Instant;

/// Told about progress.
pub type Tell = fn(Told);

/// Where a mesh stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Told {
    pub stage: MeshStage,
    /// Its place among the stages of one try, from 0.
    pub at: usize,
    /// How many stages a try has; 0: it ends when it is good enough.
    pub of: usize,
    /// The tries before this one, that failed. Nobody knows how many follow.
    pub tried: usize,
}

/// The stages of a try, in their order; after them that of the rough mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshStage {
    Skin,
    Inside,
    Sizes,
    Shapes,
    Check,
    Rough,
}

/// The stages of one try.
const STAGES: usize = MeshStage::Check as usize + 1;
/// The tries after the second may together work this many times as much as those
/// before them,
const TIMES: u64 = 8;
/// and at least this much: a first try can fail at once.
const AT_LEAST: u64 = 6000;

#[derive(Default)]
struct Shared {
    done: AtomicU64,
    /// Zero: none yet.
    limit: AtomicU64,
    before: AtomicU64,
    times: Mutex<Times>,
}

/// What each stage took in all tries together, s.
#[derive(Default)]
struct Times {
    /// The stage at work, and since when.
    at: usize,
    began: Option<Instant>,
    seconds: [f64; STAGES],
}

impl Times {
    /// The stage at work is over, and `at` begins.
    fn go_on(&mut self, at: usize) {
        self.seconds[self.at] += since(self.began);
        // A rough mesh counts to the last stage of the tries.
        (self.at, self.began) = (at.min(STAGES - 1), now());
    }
}

/// Shared by the options of all tries of one mesh.
#[derive(Clone, Default)]
pub struct Work {
    shared: Arc<Shared>,
    tell: Option<Tell>,
}

impl fmt::Debug for Work {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Work({})", self.shared.done.load(Relaxed))
    }
}

impl Work {
    pub fn new(tell: Option<Tell>) -> Work {
        let work = Work {
            shared: Arc::default(),
            tell,
        };
        work.time(0);
        work
    }

    fn time(&self, at: usize) {
        let times = self.shared.times.lock();
        times.unwrap_or_else(|e| e.into_inner()).go_on(at);
    }

    /// What each stage took so far, s, in the tries that failed too.
    ///
    /// Decision: all tries count. That of the last one alone was told before: a
    /// few seconds for a mesh somebody had waited minutes for.
    pub fn seconds(&self) -> [f64; STAGES] {
        let times = self.shared.times.lock();
        let mut times = times.unwrap_or_else(|e| e.into_inner());
        let at = times.at;
        times.go_on(at);
        times.seconds
    }

    /// Try `n` (from 0) begins; the third sets the limit for all that
    /// follow. A first try that fails early says little of what a mesh costs,
    /// so the second may end as well.
    pub fn try_begins(&self, n: usize) {
        if n == 2 {
            let done = self.shared.done.load(Relaxed);
            let more = (TIMES * done).max(AT_LEAST);
            self.shared.limit.store(done + more, Relaxed);
        }
        self.shared.before.store(n as u64, Relaxed);
    }

    /// The try works at `stage` now.
    pub fn stage(&self, stage: MeshStage) {
        self.time(stage as usize);
        self.told(stage, stage as usize, STAGES);
    }

    /// A rough mesh is made with size `n` (from 0) of those that are tried
    /// until one is good.
    pub fn rough(&self, n: usize) {
        self.time(MeshStage::Rough as usize);
        self.told(MeshStage::Rough, n, 0);
    }

    fn told(&self, stage: MeshStage, at: usize, of: usize) {
        if let Some(tell) = self.tell {
            tell(Told {
                stage,
                at,
                of,
                tried: self.shared.before.load(Relaxed) as usize,
            });
        }
    }

    /// Counts a piece of work.
    pub fn count(&self) {
        self.shared.done.fetch_add(1, Relaxed);
    }

    /// Whether the limit is reached.
    pub fn spent(&self) -> bool {
        let limit = self.shared.limit.load(Relaxed);
        limit > 0 && self.shared.done.load(Relaxed) >= limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a stage takes in a second try is added to what it took in the first.
    #[test]
    fn the_stages_of_all_tries_are_timed() {
        let work = Work::new(None);
        let pause = || std::thread::sleep(std::time::Duration::from_millis(20));
        for n in 0..2 {
            work.try_begins(n);
            work.stage(MeshStage::Skin);
            pause();
            work.stage(MeshStage::Inside);
            pause();
        }
        let [skin, inside, sizes, ..] = work.seconds();
        assert!(skin >= 0.04 && inside >= 0.04, "{skin} {inside}");
        assert_eq!(sizes, 0.0);
    }

    #[test]
    fn the_first_two_tries_have_no_limit_and_the_others_have_one_together() {
        let work = Work::default();
        work.try_begins(0);
        // It may fail at once.
        (0..100).for_each(|_| work.count());
        work.try_begins(1);
        (0..100_000).for_each(|_| work.count());
        assert!(!work.spent());
        work.try_begins(2);
        (0..700_000).for_each(|_| work.count());
        assert!(!work.spent());
        // A fourth gets nothing of its own.
        work.try_begins(3);
        (0..500_000).for_each(|_| work.count());
        assert!(work.spent());
    }
}
