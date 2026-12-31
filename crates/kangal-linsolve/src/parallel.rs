// SPDX-License-Identifier: AGPL-3.0-or-later
//! Work on several threads: the independent parts of a factor and the dense
//! steps of the others. The pieces do not depend on how many threads there
//! are, so every computer gets the same numbers. Design:
//! `docs/design/simulation-core.md`.

use crate::number::Number;
use crate::SolveError;
use faer::linalg::matmul::matmul;
use faer::linalg::triangular_solve::solve_lower_triangular_in_place;
use faer::{Accum, MatMut, MatRef, Par};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};

/// Multiplications in a piece, about a millisecond: well above the time to
/// start a thread, also on a computer that is busy with other work.
pub(crate) const PIECE: usize = 8_000_000;

/// The threads a step may use: one, where others work beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Threads {
    One,
    All,
}

impl Threads {
    fn count(self) -> usize {
        match self {
            Threads::One => 1,
            Threads::All => kangal_limits::threads(),
        }
    }
}

/// How many of `count` rows or columns make a piece when each takes `work`
/// multiplications.
fn piece(count: usize, work: usize) -> usize {
    // Whole registers of the kernels.
    PIECE.div_ceil(work.max(1)).next_multiple_of(16).min(count)
}

/// Does `run` for every one of `pieces`.
pub(crate) fn each<T: Send>(threads: Threads, pieces: Vec<T>, run: impl Fn(T) + Sync) {
    if pieces.len() < 2 || threads.count() < 2 {
        return pieces.into_iter().for_each(run);
    }
    let workers = threads.count().min(pieces.len());
    let left = Mutex::new(pieces);
    let next = || left.lock().expect("no piece panics").pop();
    let work = || {
        while let Some(piece) = next() {
            run(piece);
        }
    };
    std::thread::scope(|scope| {
        // The caller is one of them.
        (1..workers).for_each(|_| {
            scope.spawn(work);
        });
        work();
    });
}

/// Does `run` for every one of `pieces` on as many threads as the solvers may
/// use: for engines that fill their own matrices.
pub fn in_parallel<T: Send>(pieces: Vec<T>, run: impl Fn(T) + Sync) {
    each(Threads::All, pieces, run);
}

/// Counts a piece at the end of its life, also when it panics: who waits for
/// it would wait for ever.
struct Counted<'a>(&'a Mutex<usize>, &'a Condvar);

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        if let Ok(mut finished) = self.0.lock() {
            *finished += 1;
        }
        self.1.notify_one();
    }
}

/// `run` of every piece, in order. `run` gets the question whether to stop;
/// `stopped` itself is only asked on the calling thread, once for each
/// finished piece. The pieces with the most `work` begin first.
pub(crate) fn map_stoppable<T: Send, R: Send>(
    pieces: Vec<T>,
    work: impl Fn(&T) -> usize,
    stopped: &dyn Fn() -> bool,
    run: impl Fn(T, &dyn Fn() -> bool) -> Result<R, SolveError> + Sync,
) -> Result<Vec<R>, SolveError> {
    if pieces.len() < 2 || Threads::All.count() < 2 {
        let one = |p| {
            let done = run(p, stopped)?;
            if stopped() {
                return Err(SolveError::Stopped);
            }
            Ok(done)
        };
        return pieces.into_iter().map(one).collect();
    }
    let workers = Threads::All.count().min(pieces.len());
    let mut out: Vec<Option<Result<R, SolveError>>> = pieces.iter().map(|_| None).collect();
    let mut order: Vec<_> = pieces.into_iter().zip(&mut out).collect();
    order.sort_by_key(|(p, _)| work(p));
    let count = order.len();
    let mut told = false;
    let left = Mutex::new(order);
    let stop = AtomicBool::new(false);
    let (finished, more) = (Mutex::new(0), Condvar::new());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                let next = || left.lock().expect("no piece panics").pop();
                while let Some((piece, out)) = next() {
                    let _counted = Counted(&finished, &more);
                    let done = if stop.load(Relaxed) {
                        Err(SolveError::Stopped)
                    } else {
                        run(piece, &|| stop.load(Relaxed))
                    };
                    if done.is_err() {
                        stop.store(true, Relaxed);
                    }
                    *out = Some(done);
                }
            });
        }
        // One question for each finished piece: as many in every run.
        for asked in 0..count {
            let waiting = finished.lock().expect("no piece panics");
            drop(more.wait_while(waiting, |finished| *finished <= asked));
            if stop.load(Relaxed) {
                break;
            }
            if stopped() {
                told = true;
                stop.store(true, Relaxed);
            }
        }
    });
    if told {
        return Err(SolveError::Stopped);
    }
    let all: Vec<Result<R, SolveError>> = out.into_iter().flatten().collect();
    // What went wrong in one piece stopped the others: that one counts.
    let wrong = |r: &Result<R, SolveError>| matches!(r, Err(e) if *e != SolveError::Stopped);
    match all.iter().position(wrong) {
        Some(at) => all.into_iter().skip(at).take(1).collect(),
        None => all.into_iter().collect(),
    }
}

/// `out = factor a b`, or added to `out`.
pub(crate) fn product<T: Number>(
    threads: Threads,
    mut out: MatMut<T>,
    accum: Accum,
    a: MatRef<T>,
    b: MatRef<T>,
    factor: T,
) {
    let rows = piece(a.nrows(), a.ncols() * b.ncols());
    if rows == a.nrows() {
        return matmul(out, accum, a, b, factor, Par::Seq);
    }
    let mut pieces = Vec::new();
    let mut at = 0;
    while out.nrows() > 0 {
        let count = rows.min(out.nrows());
        let (own, rest) = out.split_at_row_mut(count);
        pieces.push((own, a.subrows(at, count)));
        out = rest;
        at += count;
    }
    each(threads, pieces, |(out, a)| {
        matmul(out, accum, a, b, factor, Par::Seq)
    });
}

/// Solves `l x = b` in place for every column of `b`.
pub(crate) fn solve_lower<T: Number>(threads: Threads, l: MatRef<T>, mut b: MatMut<T>) {
    let columns = piece(b.ncols(), l.nrows() * l.nrows() / 2);
    let mut pieces = Vec::new();
    while b.ncols() > 0 {
        let count = columns.min(b.ncols());
        let (own, rest) = b.split_at_col_mut(count);
        pieces.push(own);
        b = rest;
    }
    each(threads, pieces, |b| {
        solve_lower_triangular_in_place(l, b, Par::Seq)
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::Cell;

    /// Held by tests that count on the number of threads or change it.
    pub(crate) static THREADS: Mutex<()> = Mutex::new(());

    /// The caller is asked once for each piece, and its answer counts even
    /// after the last one.
    #[test]
    fn a_yes_is_never_lost() {
        let _alone = THREADS.lock();
        for at in 1..=9 {
            let asked = Cell::new(0);
            let stopped = || {
                asked.set(asked.get() + 1);
                asked.get() == at
            };
            let run = |x: usize, _: &dyn Fn() -> bool| Ok(2 * x);
            let out = map_stoppable((0..8).collect(), |x| *x, &stopped, run);
            if at <= 8 {
                assert_eq!(out, Err(SolveError::Stopped));
                assert_eq!(asked.get(), at);
            } else {
                assert_eq!(out, Ok((0..8).map(|x| 2 * x).collect()));
                assert_eq!(asked.get(), 8);
            }
        }
    }

    /// A panic comes out instead of a wait without end.
    #[test]
    #[should_panic]
    fn a_panic_comes_out() {
        let run = |x: usize, _: &dyn Fn() -> bool| {
            assert!(x != 3);
            Ok(x)
        };
        let _ = map_stoppable((0..8).collect(), |x| *x, &crate::never, run);
    }
}
