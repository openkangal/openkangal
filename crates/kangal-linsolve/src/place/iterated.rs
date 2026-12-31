// SPDX-License-Identifier: AGPL-3.0-or-later
//! A large system that is solved by iteration, elsewhere or here. The
//! preparation of the processor is made only when it is needed.

use super::log::{self, Clock, Solved};
use super::{outer, prepare, Declined, Kind, Node, Prepared, System};
use crate::{pcg_with, BlockCsr, Csr, IterResult, Operator, Prolongation, SolveError, TwoLevel};
use std::sync::{Mutex, PoisonError};

/// The other place for one matrix, and what became of it.
#[derive(Default)]
pub struct Kept {
    there: Option<Box<dyn Prepared>>,
    declined: Option<Declined>,
    /// Seconds of the preparation that no solution has taken over yet.
    prepared: f64,
}

impl Kept {
    /// May a system of the cells of a flow go elsewhere at all? A quick
    /// question before anything is made for it.
    pub fn wanted(cells: usize) -> bool {
        super::wanted(Kind::Cells, cells)
    }

    /// Prepares `system` elsewhere if that is wanted.
    pub fn of(system: &System, stopped: &dyn Fn() -> bool) -> Result<Kept, SolveError> {
        let clock = Clock::start();
        let mut out = Kept::default();
        match prepare(system, stopped) {
            None => {}
            Some(Ok(there)) => out.there = Some(there),
            Some(Err(Declined::Stopped)) => return Err(SolveError::Stopped),
            Some(Err(why)) => out.declined = Some(why),
        }
        out.prepared = clock.seconds();
        Ok(out)
    }

    /// The same for a matrix of single numbers.
    pub fn of_single(matrix: &Csr, stopped: &dyn Fn() -> bool) -> Result<Kept, SolveError> {
        Kept::of(&System::Single(matrix), stopped)
    }

    pub fn is_there(&self) -> bool {
        self.there.is_some()
    }

    /// Takes over new numbers for the same matrix; `false`: it must be
    /// prepared anew.
    pub fn renew(&self, system: &System) -> bool {
        self.there.as_ref().is_some_and(|t| t.renew(system))
    }

    /// The solution from there; `None`: the processor must do it.
    pub fn solve(
        &mut self,
        a: &dyn Operator,
        b: &[f64],
        tol: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Option<IterResult>, SolveError> {
        let Some(there) = &self.there else {
            return Ok(None);
        };
        let clock = Clock::start();
        match outer(a, &**there, b, tol, stopped) {
            Ok(out) => {
                log::add([Solved {
                    unknowns: b.len(),
                    card: Some(there.name().to_owned()),
                    rounds: out.iterations,
                    seconds: clock.seconds() + std::mem::take(&mut self.prepared),
                    declined: None,
                }]);
                Ok(Some(out))
            }
            Err(Declined::Stopped) => Err(SolveError::Stopped),
            Err(why) => {
                self.prepared += clock.seconds();
                self.declined = Some(why);
                self.there = None;
                Ok(None)
            }
        }
    }
}

/// Solves with what is `kept`, and with `here` when that does not do it.
pub fn on_card(
    kept: &mut Kept,
    a: &dyn Operator,
    b: &[f64],
    tol: f64,
    stopped: &dyn Fn() -> bool,
    here: impl FnOnce() -> Result<IterResult, SolveError>,
) -> Result<Vec<f64>, SolveError> {
    if let Some(out) = kept.solve(a, b, tol, stopped)? {
        return Ok(out.x);
    }
    let clock = Clock::start();
    let out = here()?;
    log::add([Solved {
        unknowns: b.len(),
        card: None,
        rounds: out.iterations,
        seconds: clock.seconds() + std::mem::take(&mut kept.prepared),
        declined: kept.declined.clone(),
    }]);
    Ok(out.x)
}

/// The iterative solution of a solid with mid-side nodes.
pub struct Iterated {
    coarse: Prolongation,
    /// Of the coarse factor, bytes.
    memory: usize,
    kept: Mutex<Kept>,
    /// The preconditioner of the processor.
    levels: Mutex<Option<std::sync::Arc<TwoLevel>>>,
}

impl Iterated {
    /// Prepares the solution with `matrix`; `nodes` are asked for only when
    /// it may go elsewhere.
    pub fn new(
        matrix: &BlockCsr,
        coarse: Prolongation,
        nodes: impl FnOnce() -> Vec<Node>,
        memory: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Iterated, SolveError> {
        let kept = if kangal_limits::place() == kangal_limits::Place::Processor {
            Kept::default()
        } else {
            let system = System::Solid {
                matrix,
                coarse: &coarse,
                nodes: &nodes(),
            };
            Kept::of(&system, stopped)?
        };
        let out = Iterated {
            coarse,
            memory,
            kept: Mutex::new(kept),
            levels: Mutex::new(None),
        };
        // What the processor refuses is refused before anything is solved.
        if !out.is_elsewhere() {
            out.levels(matrix, stopped)?;
        }
        Ok(out)
    }

    /// Solutions elsewhere come one after the other.
    pub fn is_elsewhere(&self) -> bool {
        self.kept().is_there()
    }

    fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn levels(
        &self,
        matrix: &BlockCsr,
        stopped: &dyn Fn() -> bool,
    ) -> Result<std::sync::Arc<TwoLevel>, SolveError> {
        let mut levels = self.levels.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(there) = &*levels {
            return Ok(there.clone());
        }
        let made = TwoLevel::new(matrix, self.coarse.clone(), self.memory, stopped)?;
        Ok(levels.insert(std::sync::Arc::new(made)).clone())
    }

    /// The solution for `b`, with the matrix this was made of.
    pub fn solve(
        &self,
        matrix: &BlockCsr,
        b: &[f64],
        tol: f64,
        rounds: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<f64>, SolveError> {
        let here = || {
            let levels = self.levels(matrix, stopped)?;
            let near = levels.of(matrix);
            pcg_with(matrix, &near, b, tol, rounds, stopped)
        };
        // Several threads may solve here at the same time, but not there.
        let mut kept = self.kept();
        if kept.is_there() {
            return on_card(&mut kept, matrix, b, tol, stopped, here);
        }
        let mut own = Kept {
            there: None,
            declined: kept.declined.clone(),
            prepared: std::mem::take(&mut kept.prepared),
        };
        drop(kept);
        on_card(&mut own, matrix, b, tol, stopped, here)
    }
}
