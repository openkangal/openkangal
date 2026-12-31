// SPDX-License-Identifier: AGPL-3.0-or-later
//! The jobs of others on this computer: they arrive in pieces, wait for
//! their turn, are computed in a worker and kept until they were fetched.

use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use kangal_simjob::{compute, ErrorKind, Program, Seen, Stage};

use crate::friends::one_line;
use crate::host::Limits;
use crate::pieces::{hashes, piece, Coming};
use crate::wire::{JobId, State, LOG};
use crate::Hash;

/// A job nobody asked for so long is thrown away.
const KEPT: Duration = Duration::from_secs(24 * 3600);
/// Of one friend at the same time.
const MOST_OF_ONE: usize = 8;
/// And of all together.
const MOST_OF_ALL: usize = 64;
/// Signs of the name of a job in the list here.
const LABEL: usize = 120;
/// How often a job that waits looks whether it is still wanted.
const TICK: Duration = Duration::from_millis(200);

struct Held {
    of: Hash,
    job: String,
    label: String,
    /// The input while it arrives.
    coming: Option<Coming>,
    /// Bytes of input and output it holds or will.
    size: u64,
    state: State,
    log: Vec<String>,
    output: Option<Arc<Vec<u8>>>,
    /// Asked for last.
    seen: Instant,
    stopped: bool,
    /// Its place among those that wait.
    turn: u64,
}

#[derive(Default)]
struct All {
    held: BTreeMap<JobId, Held>,
    running: usize,
    closed: bool,
    /// Turns given so far, and the last one of each friend.
    turns: u64,
    last: BTreeMap<Hash, u64>,
}

impl All {
    fn turn(&mut self) -> u64 {
        self.turns += 1;
        self.turns
    }

    /// Whose turn it is when there is room: of the friends with the fewest
    /// that run the one that waited longest for its last turn, and of that one
    /// the job that came first.
    fn next(&self) -> Option<JobId> {
        let running = |of: &Hash| {
            let own = self.held.values().filter(|h| h.of == *of);
            own.filter(|h| matches!(h.state, State::Runs { .. }))
                .count()
        };
        let waits = |h: &Held| h.state == State::Waits && !h.stopped;
        let all = self.held.iter().filter(|(_, h)| waits(h));
        let first = all.min_by_key(|(_, h)| {
            let last = self.last.get(&h.of).copied().unwrap_or(0);
            (running(&h.of), last, h.turn)
        });
        first.map(|(id, _)| *id)
    }
}

/// A row for the person at this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub of: Hash,
    pub label: String,
    pub runs: bool,
    pub is_over: bool,
}

pub(crate) struct Jobs {
    all: Mutex<All>,
    changed: Condvar,
    limits: Limits,
    program: Program,
    /// What it does for others at all.
    known: &'static [&'static str],
}

fn unknown() -> String {
    "it does not know this computation".into()
}

impl Jobs {
    pub fn new(limits: Limits, program: Program, known: &'static [&'static str]) -> Arc<Jobs> {
        Arc::new(Jobs {
            all: Mutex::default(),
            changed: Condvar::new(),
            limits,
            program,
            known,
        })
    }

    fn lock(&self) -> MutexGuard<'_, All> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Job `id` when it is one of `of`; it has been asked for.
    fn with<T>(&self, of: &Hash, id: &JobId, f: impl FnOnce(&mut Held) -> T) -> Result<T, String> {
        let mut all = self.lock();
        let own = all.held.get_mut(id).filter(|h| h.of == *of);
        let own = own.ok_or_else(unknown)?;
        own.seen = Instant::now();
        Ok(f(own))
    }

    /// Takes up a job, or finds the one of this id again. The pieces it
    /// lacks; empty: it is whole or was begun already.
    pub fn offer(
        &self,
        of: &Hash,
        id: JobId,
        (job, label): (String, String),
        length: u64,
        pieces: Vec<Hash>,
    ) -> Result<Vec<u32>, String> {
        // Looked at before anything of it is taken.
        if !self.known.contains(&job.as_str()) {
            return Err("it does not compute such things for others".into());
        }
        let mut all = self.lock();
        if let Some(own) = all.held.get_mut(&id) {
            let same = own.of == *of && own.coming.as_ref().is_none_or(|c| c.is(length, &pieces));
            own.seen = Instant::now();
            return match (same, &own.coming) {
                (false, _) => Err(unknown()),
                (true, Some(coming)) => Ok(coming.lacks()),
                (true, None) => Ok(Vec::new()),
            };
        }
        if all.closed {
            return Err("it stops computing for others".into());
        }
        if all.held.values().filter(|h| h.of == *of).count() >= MOST_OF_ONE {
            return Err(format!(
                "it has {MOST_OF_ONE} computations of yours already"
            ));
        }
        if all.held.len() >= MOST_OF_ALL {
            return Err("too many computations wait there".into());
        }
        // What is held waits in memory, in no file that could stay behind.
        let held: u64 = all.held.values().map(|h| h.size).sum();
        let most = self.limits.bytes();
        if held.saturating_add(length) > most {
            return Err(format!(
                "it takes {} MB at the most from others, of which {} are in use",
                most >> 20,
                held >> 20
            ));
        }
        let coming = Coming::new(length, pieces).ok_or("its pieces do not fit its length")?;
        let lacks = coming.lacks();
        all.held.insert(
            id,
            Held {
                of: *of,
                job,
                label: one_line(&label, LABEL),
                coming: Some(coming),
                size: length,
                state: State::Comes,
                log: Vec::new(),
                output: None,
                seen: Instant::now(),
                stopped: false,
                turn: 0,
            },
        );
        Ok(lacks)
    }

    /// False: the piece arrived damaged.
    pub fn take(&self, of: &Hash, id: &JobId, number: u32, bytes: &[u8]) -> Result<bool, String> {
        self.with(of, id, |own| match &mut own.coming {
            Some(coming) => coming.take(number, bytes),
            // Begun already: a piece sent twice.
            None => true,
        })
    }

    /// Lets a job begin that is whole. One that did already goes on.
    pub fn begin(self: &Arc<Self>, of: &Hash, id: &JobId) -> Result<(), String> {
        let turn = self.lock().turn();
        let input = self.with(of, id, |own| {
            let Some(coming) = own.coming.take() else {
                return Ok(None);
            };
            if !coming.lacks().is_empty() {
                own.coming = Some(coming);
                return Err("it is not whole yet".to_owned());
            }
            own.state = State::Waits;
            own.turn = turn;
            Ok(coming.whole().map(|input| (own.job.clone(), input)))
        })??;
        let Some((job, input)) = input else {
            return Ok(());
        };
        let (own, id) = (self.clone(), *id);
        let thread = std::thread::Builder::new().name("job of another".into());
        let begun = thread.spawn(move || own.compute(&id, &job, input));
        begun.map(|_| ()).map_err(|e| {
            self.ends(&id, Err((ErrorKind::Start, e.to_string())));
            e.to_string()
        })
    }

    /// Waits for its turn, then computes. On a thread of its own.
    fn compute(&self, id: &JobId, job: &str, input: Vec<u8>) {
        let mut all = self.lock();
        while (all.running >= self.limits.at_once || all.next() != Some(*id)) && !gone(&all, id) {
            let waited = self.changed.wait_timeout(all, TICK);
            all = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        if gone(&all, id) {
            drop(all);
            return self.ends(id, Err((ErrorKind::Cancelled, String::new())));
        }
        all.running += 1;
        let turn = all.turn();
        let of = all.held.get(id).map(|h| h.of);
        if let Some(of) = of {
            all.last.insert(of, turn);
        }
        if let Some(own) = all.held.get_mut(id) {
            own.state = State::Runs {
                stage: None,
                fraction: None,
            };
        }
        drop(all);
        // There may be room for the next one too.
        self.changed.notify_all();
        let run = || compute(&self.program, job, input, &Watched { jobs: self, id });
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
        self.lock().running -= 1;
        self.changed.notify_all();
        let fault = Err((ErrorKind::Protocol, "a fault of the program there".into()));
        self.ends(id, outcome.unwrap_or(fault));
    }

    fn ends(&self, id: &JobId, outcome: Result<Vec<u8>, (ErrorKind, String)>) {
        let mut all = self.lock();
        let others = all.held.iter().filter(|(other, _)| *other != id);
        let others: u64 = others.map(|(_, h)| h.size).sum();
        if let Some(own) = all.held.get_mut(id) {
            own.state = match outcome {
                Ok(output) if others + output.len() as u64 > self.limits.bytes() => {
                    own.size = 0;
                    let text = "its answer is larger than what others may keep there".into();
                    State::Failed {
                        kind: ErrorKind::OutOfMemory,
                        text,
                    }
                }
                Ok(output) => {
                    own.size = output.len() as u64;
                    let state = State::Done {
                        length: own.size,
                        pieces: hashes(&output),
                    };
                    own.output = Some(Arc::new(output));
                    state
                }
                Err((kind, text)) => {
                    own.size = 0;
                    State::Failed { kind, text }
                }
            };
        }
    }

    /// How it stands, and its log after `after` lines.
    pub fn look(&self, of: &Hash, id: &JobId, after: u32) -> (State, Vec<String>) {
        let own = self.with(of, id, |own| {
            let log = own.log.iter().skip(after as usize).cloned();
            (own.state.clone(), log.collect())
        });
        own.unwrap_or((State::Unknown, Vec::new()))
    }

    pub fn piece(&self, of: &Hash, id: &JobId, number: u32) -> Result<Vec<u8>, String> {
        let output = self.with(of, id, |own| own.output.clone())?;
        let output = output.ok_or("it is not computed yet")?;
        let own = piece(&output, number as usize).ok_or("there is no such piece")?;
        Ok(own.to_vec())
    }

    /// Ends a job and throws it away.
    pub fn stop(&self, of: &Hash, id: &JobId) {
        let mut all = self.lock();
        if all.held.get(id).is_some_and(|h| h.of == *of) {
            // Its thread sees that it is gone.
            all.held.remove(id);
        }
        drop(all);
        self.changed.notify_all();
    }

    /// The person at this computer ends a job; its owner hears of it.
    pub fn end_all(&self) {
        let mut all = self.lock();
        for own in all.held.values_mut().filter(|h| h.output.is_none()) {
            own.stopped = true;
        }
        drop(all);
        self.changed.notify_all();
    }

    /// Nothing new, and all that runs ends.
    pub fn close(&self) {
        let mut all = self.lock();
        all.closed = true;
        all.held.clear();
        drop(all);
        self.changed.notify_all();
    }

    /// Throws away what nobody asked for in a long time, and what belongs to
    /// somebody who is no friend any more.
    pub fn sweep(&self, is_friend: impl Fn(&Hash) -> bool) {
        let mut all = self.lock();
        all.held
            .retain(|_, h| h.seen.elapsed() < KEPT && is_friend(&h.of));
        all.last.retain(|of, _| is_friend(of));
        drop(all);
        self.changed.notify_all();
    }

    pub fn rows(&self) -> Vec<Row> {
        let all = self.lock();
        let row = |h: &Held| Row {
            of: h.of,
            label: h.label.clone(),
            runs: matches!(h.state, State::Runs { .. }),
            is_over: matches!(h.state, State::Done { .. } | State::Failed { .. }),
        };
        all.held.values().map(row).collect()
    }
}

/// Is job `id` thrown away or to be stopped?
fn gone(all: &All, id: &JobId) -> bool {
    all.held.get(id).is_none_or(|h| h.stopped)
}

/// Notes what the worker of a job reports.
struct Watched<'a> {
    jobs: &'a Jobs,
    id: &'a JobId,
}

impl Watched<'_> {
    fn change(&self, f: impl FnOnce(&mut Held)) {
        if let Some(own) = self.jobs.lock().held.get_mut(self.id) {
            f(own);
        }
    }
}

impl Seen for Watched<'_> {
    fn stage(&self, stage: Stage) {
        self.change(|own| {
            own.state = State::Runs {
                stage: Some(stage),
                fraction: None,
            };
        });
    }

    fn fraction(&self, new: f64) {
        self.change(|own| {
            if let State::Runs { fraction, .. } = &mut own.state {
                *fraction = Some(new);
            }
        });
    }

    fn log(&self, line: &str) {
        self.change(|own| {
            if own.log.len() < LOG {
                own.log.push(line.to_owned());
            }
        });
    }

    fn stopped(&self) -> bool {
        gone(&self.jobs.lock(), self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash;

    fn jobs() -> Arc<Jobs> {
        let limits = Limits {
            at_once: 1,
            threads: 1,
            memory: 1,
            hours: 1,
        };
        Jobs::new(limits, Program::at("there is no such program"), &["rod"])
    }

    fn named() -> (String, String) {
        ("rod".into(), "Rod.1".into())
    }

    #[test]
    fn the_same_offer_twice_is_one_job() {
        let jobs = jobs();
        let (of, id) = ([1; 32], [2; 16]);
        let list = vec![hash(b"abc")];
        assert_eq!(jobs.offer(&of, id, named(), 3, list.clone()), Ok(vec![0]));
        assert_eq!(jobs.offer(&of, id, named(), 3, list.clone()), Ok(vec![0]));
        assert!(jobs.begin(&of, &id).is_err(), "it lacks a piece");
        assert_eq!(jobs.take(&of, &id, 0, b"abd"), Ok(false));
        assert_eq!(jobs.take(&of, &id, 0, b"abc"), Ok(true));
        jobs.begin(&of, &id).unwrap();
        jobs.begin(&of, &id).unwrap();
        assert_eq!(jobs.offer(&of, id, named(), 3, list), Ok(Vec::new()));
        assert_eq!(jobs.rows().len(), 1);
        // The program is not there: it fails, and says so.
        let until = Instant::now() + Duration::from_secs(20);
        while !jobs.rows()[0].is_over && Instant::now() < until {
            std::thread::sleep(TICK / 10);
        }
        let (state, _) = jobs.look(&of, &id, 0);
        assert!(
            matches!(
                &state,
                State::Failed {
                    kind: ErrorKind::Start,
                    ..
                }
            ),
            "{state:?}"
        );
    }

    /// One sends three, then another two: they take turns.
    #[test]
    fn friends_take_turns() {
        let jobs = jobs();
        for (of, id) in [(1, 1), (1, 2), (1, 3), (2, 4), (2, 5)] {
            let of = [of; 32];
            jobs.offer(&of, [id; 16], named(), 0, Vec::new()).unwrap();
            let mut all = jobs.lock();
            let turn = all.turn();
            let own = all.held.get_mut(&[id; 16]).unwrap();
            (own.state, own.turn) = (State::Waits, turn);
        }
        let runs = State::Runs {
            stage: None,
            fraction: None,
        };
        let mut order = Vec::new();
        let mut all = jobs.lock();
        while let Some(id) = all.next() {
            order.push(id[0]);
            let turn = all.turn();
            let own = all.held.get_mut(&id).unwrap();
            own.state = runs.clone();
            let of = own.of;
            all.last.insert(of, turn);
            // While the first of a friend runs, another friend comes first.
            if order == [1] {
                assert_eq!(all.next(), Some([4; 16]));
            }
            all.held.remove(&id);
        }
        assert_eq!(order, [1, 4, 2, 5, 3]);
    }

    #[test]
    fn nobody_fills_the_list() {
        let jobs = jobs();
        let offer = |of: u8, id: u8| jobs.offer(&[of; 32], [id; 16], named(), 0, Vec::new());
        for k in 0..MOST_OF_ALL {
            let of = k / MOST_OF_ONE;
            assert!(offer(of as u8, k as u8).is_ok());
        }
        assert!(offer(0, 200).is_err() && offer(99, 201).is_err());
        jobs.stop(&[0; 32], &[0; 16]);
        assert!(offer(99, 201).is_ok());
    }

    #[test]
    fn an_answer_that_is_too_large_is_not_kept() {
        let limits = Limits {
            at_once: 1,
            threads: 1,
            memory: 0,
            hours: 1,
        };
        let jobs = Jobs::new(limits, Program::at("none"), &["rod"]);
        let (of, id) = ([1; 32], [2; 16]);
        jobs.offer(&of, id, named(), 0, Vec::new()).unwrap();
        jobs.ends(&id, Ok(vec![0; 9]));
        let kind = ErrorKind::OutOfMemory;
        assert!(matches!(jobs.look(&of, &id, 0).0, State::Failed { kind: k, .. } if k == kind));
    }

    #[test]
    fn a_job_is_its_owners_alone_and_no_more_than_allowed() {
        let jobs = jobs();
        let (of, other, id) = ([1; 32], [9; 32], [2; 16]);
        jobs.offer(&of, id, named(), 3, vec![hash(b"abc")]).unwrap();
        assert!(jobs
            .offer(&other, id, named(), 3, vec![hash(b"abc")])
            .is_err());
        assert_eq!(jobs.look(&other, &id, 0).0, State::Unknown);
        assert!(jobs.take(&other, &id, 0, b"abc").is_err());
        assert!(jobs.piece(&other, &id, 0).is_err());
        jobs.stop(&other, &id);
        assert_eq!(jobs.look(&of, &id, 0).0, State::Comes);
        let much = 1u64 << 40;
        let pieces = vec![[0; 32]; crate::pieces::count(much) as usize];
        assert!(jobs.offer(&of, [3; 16], named(), much, pieces).is_err());
        let run = ("run_package".to_owned(), "Rod.1".to_owned());
        assert!(jobs.offer(&of, [4; 16], run, 0, Vec::new()).is_err());
        jobs.sweep(|k| *k != of);
        assert!(jobs.rows().is_empty());
        jobs.close();
        assert!(jobs.offer(&of, id, named(), 0, Vec::new()).is_err());
    }
}
