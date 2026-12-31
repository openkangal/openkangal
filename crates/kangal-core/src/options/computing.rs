// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the computations may take of the computer, and where they run
//! (docs/design/simulation-core.md, "Threads and memory";
//! docs/design/simulation-jobs.md). The crate of the workbench registers the
//! rows; they are here because the session hands them on.

use super::row::{Row, RowKind};
use super::table::ANALYSIS;
use super::{Options, RowValue};

/// The largest number of threads that can be asked for: more than any
/// computer this runs on.
const MOST_THREADS: i64 = 256;
/// Of the memory, GB.
const MOST_MEMORY: i64 = 1024;
/// Without a file system there are no processes, and a program there can
/// never have more memory than what is usual.
fn on_a_desktop(_: &Options) -> bool {
    crate::platform::file_backup()
}

const fn row(key: &'static str, stored: &'static str, kind: RowKind) -> Row {
    Row::new(key, stored, &ANALYSIS, "og_computing", kind)
}

/// The threads at the same time; 0: as many as the computer runs.
pub static THREADS: Row = row(
    "o_ana_threads",
    "computing_threads",
    RowKind::Whole {
        default: 0,
        min: 0,
        max: MOST_THREADS,
    },
)
.shown(on_a_desktop);

/// The memory for the equations of a study, GB.
pub static MEMORY: Row = row(
    "o_ana_memory",
    "computing_memory",
    RowKind::Whole {
        default: (kangal_limits::USUAL_MEMORY >> 30) as i64,
        min: 1,
        max: MOST_MEMORY,
    },
)
.shown(on_a_desktop);

/// Where large systems are solved: in the order of `kangal_limits::Place`.
pub static PLACE: Row = row(
    "o_ana_place",
    "computing_place",
    RowKind::Choice {
        names: &["automatic", "processor", "card"],
        labels: &["place_automatic", "place_processor", "place_card"],
        default: 0,
    },
)
.shown(on_a_desktop);

/// Studies are computed in a process of their own.
pub static APART: Row =
    row("o_ana_apart", "computing_apart", RowKind::Flag(true)).shown(on_a_desktop);

/// What [`apply`] hands on: it runs only when one of them changes.
pub fn handed_on(o: &Options) -> (i64, i64, usize) {
    (o.whole(&THREADS), o.whole(&MEMORY), o.choice(&PLACE))
}

/// Gives the limits in `o` to everything that computes in this process.
pub fn apply(o: &Options) {
    let threads = o.whole(&THREADS);
    kangal_limits::limit_threads(match threads {
        ..=0 => usize::MAX,
        n => n as usize,
    });
    kangal_limits::limit_memory(kangal_limits::gigabytes(o.whole(&MEMORY).max(1) as usize));
    kangal_limits::set_place(match o.choice(&PLACE) {
        1 => kangal_limits::Place::Processor,
        2 => kangal_limits::Place::Card,
        _ => kangal_limits::Place::Automatic,
    });
}

/// The threads a computation of this process has.
pub fn threads() -> usize {
    kangal_limits::threads()
}

/// `o` for one of `of` computations at the same time: its part of the threads,
/// and `memory` GB.
pub fn shared_out(o: &Options, of: usize, memory: usize) -> Options {
    let mut out = o.clone();
    if of > 1 {
        let own = (kangal_limits::threads() / of).clamp(1, MOST_THREADS as usize);
        // One an administrator set stays as it is.
        let _ = out.set(&THREADS, &RowValue::Whole(own as i64));
    }
    let _ = out.set(
        &MEMORY,
        &RowValue::Whole(memory.min(MOST_MEMORY as usize) as i64),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The limits are those of the whole program: more memory and fewer
    /// threads change no result of a test that runs at the same time.
    #[test]
    fn what_is_set_reaches_the_solvers() {
        let mut o = Options::default();
        apply(&o);
        assert_eq!(kangal_limits::thread_limit(), usize::MAX);
        assert_eq!(kangal_limits::memory(), kangal_limits::USUAL_MEMORY);
        o.set(&THREADS, &RowValue::Whole(1)).unwrap();
        o.set(&MEMORY, &RowValue::Whole(7)).unwrap();
        o.set(&PLACE, &RowValue::Choice(1)).unwrap();
        apply(&o);
        assert_eq!(kangal_limits::place(), kangal_limits::Place::Processor);
        assert_eq!(kangal_limits::threads(), 1);
        assert_eq!(kangal_limits::memory(), kangal_limits::gigabytes(7));
        apply(&Options::default());
        assert_eq!(kangal_limits::thread_limit(), usize::MAX);
        assert_eq!(kangal_limits::place(), kangal_limits::Place::Automatic);
    }
}
