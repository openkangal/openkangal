// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way through the stages: how large each step is, when one is taken
//! again in smaller ones, and where the load stops short. Design:
//! `docs/design/nonlinear.md`, "Steps".

use super::anew::{self, Eye, Why};
use super::bolts::Pulling;
use super::calming::{Calm, LEAST};
use super::creep;
use super::element::Ask;
use super::forces::{Factors, Memories};
use super::inertia::Masses;
use super::newton::{Balanced, Failure, Newton, State};
use super::plastic::Memory;
use super::point::PointFault;
use super::record::Record;
use super::relaxing;
use super::rooms::{self, Joined};
use super::setup::Ready;
use super::{changing, standing};
use super::{
    Cause, Ending, Keep, Law, Limit, NonlinearError, Outcome, Paused, Progress, Reached, Study,
    Watch,
};
use crate::coupling::{Contact, ContactLaw};
use kangal_linsolve::SolveError;

/// A step that failed is taken again at this part of its size.
pub(super) const CUT: f64 = 0.35;
/// A step may grow by this when the last one was easy.
const GROWTH: f64 = 1.5;
/// A time that starts with a load begins with steps this small, as a part of
/// the stage, may go down to the second and grows faster: creep slows down
/// over decades of time.
const FIRST_CREEP: f64 = 1e-4;
const LEAST_CREEP: f64 = 1e-9;
const GROWTH_CREEP: f64 = 2.0;
/// What dies away of a stress in a step counts as this part of an error: a
/// tenth of the stress may go when creep may be off by a hundredth.
const DIED: f64 = 0.1;
/// How far faces that touch may turn in a step, whose directions are those of
/// its start: about six degrees.
const TURN: f64 = 0.1;
/// How far faces that press may slide on each other in a step, in distances
/// between two nodes: a push arrives where they were met at its start.
const SLIDE: f64 = 0.5;
/// A step may bring parts of a body together by this part of the way they surely
/// had, so that one that is still taken does not lead them through each other.
const NEARED: f64 = 0.6;
/// A step that slid further than allowed by this factor is taken again.
const TOO_FAR: f64 = 1.5;
/// Iterations up to which a step was easy, and from which it was hard.
const EASY: usize = 6;
const HARD: usize = 10;
/// A stage takes at most so many tries, with damping or creep at most the
/// second number: without an end a contact that opens and shuts, or a load just
/// below a collapse, goes on for hours in steps of the smallest size. Steps the
/// person wants short get four times what they need.
const TRIES: usize = 400;
const TRIES_SLOW: usize = 4000;

/// The most tries of a way whose longest step is this part of it.
pub(super) fn tries(usual: usize, longest: f64) -> usize {
    usual.max((4.0 / longest).ceil() as usize)
}

/// Less than this part of a step is no step of its own: the one before goes on to
/// the end. So the last step may be this much longer than the smallest one, and
/// counts as that: cut again it would be the same, without an end.
const CRUMB: f64 = 1.2;
/// Yielding of this part of the volume makes a limit one of plastic flow.
const FLOWS: f64 = 1e-3;
/// A motion that comes back from its forces less exactly than this is not
/// held; a slender part leaves about 1e-6.
const LOOSE: f64 = 1e-2;

/// Computes a study. `Err` only for one that cannot begin; how one that has
/// begun ended is in [`Outcome::ending`].
pub fn run(study: &Study, watch: &mut Watch) -> Result<Outcome, NonlinearError> {
    run_on(study, None, watch)
}

/// [`run`] from a kept state on: the stages that led there stand in the study
/// as well and are not gone through again. The first entry of the history is
/// that state.
pub fn run_on(
    study: &Study,
    from: Option<&Paused>,
    watch: &mut Watch,
) -> Result<Outcome, NonlinearError> {
    if study.stages.is_empty() {
        return Err(NonlinearError::Input("a study needs a stage"));
    }
    rooms::check(study)?;
    if let Some(how) = &study.puts_right {
        return match from {
            None => anew::run(study, how, watch),
            Some(_) => Err(NonlinearError::NotYet(
                "elements put right in a study that goes on from a kept state",
            )),
        };
    }
    if !study.there.is_empty() {
        standing::check(study)?;
        super::uneven::check(study)?;
        return changing::run(study, from, watch);
    }
    let ready = Ready::new(study, watch.memory, watch.stopped)?;
    ready.refuse_loose(watch.stopped)?;
    let until = study.stages.len();
    let leg = Leg {
        until,
        from,
        eye: None,
        eases: false,
    };
    Ok(walk(ready, leg, watch)?.outcome)
}

/// A part of the stages, up to number `until`, from a state on.
pub(super) struct Leg<'f> {
    pub until: usize,
    pub from: Option<&'f Paused>,
    /// Sees when elements are to be put right.
    pub eye: Option<Eye>,
    /// The state is not in balance: what is left is let go first, while loads
    /// and supports stand.
    pub eases: bool,
}

pub(super) struct Walked {
    pub outcome: Outcome,
    /// The state at the end when it went all the way and more stages follow.
    pub last: Option<Paused>,
    /// The elements are to be put right in `last`, in the middle of a stage.
    pub worn: Option<Why>,
}

/// Goes through the stages of a study made ready.
pub(super) fn walk(ready: Ready, leg: Leg, watch: &mut Watch) -> Result<Walked, NonlinearError> {
    // Nothing jumps where the answer is the same whatever the steps.
    let drag = ready.study.drag.filter(|_| !ready.is_same_any_way());
    let volumes = drag.map(|_| Masses::new(&ready, &vec![1.0; ready.solids.len()]));
    let volumes = volumes.transpose()?;
    let mut way = Way::new(&ready, watch);
    way.calm = volumes
        .as_ref()
        .zip(drag)
        .map(|(v, part)| Calm::new(v, part));
    way.until = leg.until;
    if let Some(from) = leg.from {
        way.go_on(from)?;
    }
    way.eye = leg.eye.map(|mut eye| {
        eye.begin(&way.state);
        eye
    });
    let eased = match leg.eases {
        true => way.ease()?,
        false => None,
    };
    let ending = match eased {
        Some(ending) => ending,
        None => way.go()?,
    };
    let paused = way.paused.take();
    if ending == Ending::Complete && leg.until < ready.study.stages.len() {
        way.pause(leg.until - 1);
    }
    if let Some((stage, _)) = way.worn {
        way.pause(stage);
        if let Some(state) = &mut way.paused {
            // The stage goes on from here.
            state.stages = stage;
        }
    }
    let worn = way.worn.map(|w| w.1);
    let (record, last) = (way.record, way.paused);
    Ok(Walked {
        outcome: Outcome {
            history: record.history,
            kept: record.kept,
            ending,
            meshes: ready.meshes,
            ties: ready.ties,
            paused,
            righted: Vec::new(),
        },
        last,
        worn,
    })
}

pub(super) struct Way<'a> {
    pub ready: &'a Ready<'a>,
    pub progress: &'a mut dyn FnMut(&Progress) -> bool,
    pub newton: Newton<'a>,
    pub record: Record<'a>,
    pub state: State,
    /// The stages before this one are done already.
    pub begins: usize,
    /// It ends before this one.
    pub until: usize,
    pub calm: Option<Calm<'a>>,
    /// The next balanced step says how strong the drag is to be.
    pub learns: bool,
    /// While the loads stand: how much of the stage the step would take.
    pub span: Option<f64>,
    /// The last state that is to be kept.
    pub paused: Option<Paused>,
    /// Sees when elements are to be put right, and the stage and the reason
    /// when they are.
    pub eye: Option<Eye>,
    pub worn: Option<(usize, Why)>,
}

/// Why a step is not taken as it is.
pub(super) enum Failed {
    Stopped,
    TooLarge(usize),
    Soft,
    Distorted {
        body: usize,
        at: [f64; 3],
    },
    NoBalance(f64),
    /// A point gained too much plastic strain at once, or the stress changed
    /// too much while it crept.
    Strained,
    /// The law of a body gave no answer.
    Law {
        body: usize,
        at: [f64; 3],
        fault: PointFault,
    },
    /// A point went past the end of its curve.
    Beyond {
        strain: f64,
        last: f64,
    },
}

/// A law that says how much of a step it can take is believed between these.
const LEAST_SHARE: f64 = 0.05;
const MOST_SHARE: f64 = 0.9;

impl Failed {
    /// The part of a step to try next.
    pub fn share(&self) -> f64 {
        match self {
            Failed::Law {
                fault: PointFault::TooLong(share),
                ..
            } if share.is_finite() => share.clamp(LEAST_SHARE, MOST_SHARE),
            _ => CUT,
        }
    }
}

/// How a stage ended early.
pub(super) enum Early {
    Stopped,
    /// The elements are to be put right before it goes on.
    Worn(Why),
    Limit(Cause),
}

impl<'a> Way<'a> {
    pub fn new(ready: &'a Ready<'a>, watch: &'a mut Watch) -> Way<'a> {
        let state = ready.untouched();
        Way {
            ready,
            newton: Newton {
                ready,
                stopped: watch.stopped,
                scale: 0.0,
                reuse: Default::default(),
                inertia: None,
                unsettled: None,
            },
            progress: &mut *watch.progress,
            record: Record::new(ready),
            state,
            begins: 0,
            until: ready.study.stages.len(),
            calm: None,
            learns: true,
            span: None,
            paused: None,
            eye: None,
            worn: None,
        }
    }

    pub fn go(&mut self) -> Result<Ending, NonlinearError> {
        let stages = &self.ready.study.stages;
        for (i, stage) in stages.iter().enumerate().take(self.until).skip(self.begins) {
            let led = stage.led(self.ready.study.model).map(|mut to| {
                for (to, hold) in to.iter_mut().zip(&self.state.past.holds) {
                    *to = to.map(|to| hold.tension + stage.pulled * (to - hold.tension));
                }
                to
            });
            let from = self.state.factors.clone();
            let to = Factors {
                loads: stage.loads.clone(),
                moved: stage.moved,
                hours: self.hours_after(i, from.hours),
                comes: stage.comes,
                eased: 1.0,
                pulling: led.map(|to| Pulling { part: 1.0, to }),
            };
            self.learns = true;
            let ended = match stage.follow {
                Some(how) => self.follow(i, how, &from, &to)?,
                None => self.stage(i, &from, &to)?,
            };
            if let Some((_, Early::Worn(why))) = ended {
                self.worn = Some((i, why));
                return Ok(Ending::Stopped);
            }
            let last = i + 1 == self.until;
            if ended.is_some() || last || self.ready.study.keep == Keep::Ends {
                self.record.keep(&self.state);
            }
            match ended {
                None if stage.pause => self.pause(i),
                None => {}
                Some((_, Early::Stopped | Early::Worn(_))) => return Ok(Ending::Stopped),
                Some((part, Early::Limit(cause))) => {
                    let folds = matches!(cause, Cause::Distorted { .. } | Cause::NoBalance { .. });
                    if folds && self.eye.is_some() {
                        self.worn = Some((i, Why::Stuck));
                    }
                    return Ok(Ending::Limit(Limit {
                        cause,
                        at: Reached { stage: i, part },
                        stage: stage.name.clone(),
                        spread: self.record.last().spread,
                        moving: self.record.moving,
                    }));
                }
            }
        }
        Ok(Ending::Complete)
    }

    /// The time at the end of stage `i`, which begins at `now`. Where elements
    /// are put right it may go on in the middle of the stage.
    fn hours_after(&self, i: usize, now: f64) -> f64 {
        let stages = &self.ready.study.stages;
        match self.ready.study.puts_right {
            Some(_) => stages[..=i].iter().map(|s| s.hours).sum(),
            None => now + stages[i].hours,
        }
    }

    /// Lets go what is out of balance while loads and supports stand; how it
    /// ended when it does not come to rest.
    fn ease(&mut self) -> Result<Option<Ending>, NonlinearError> {
        let eye = self.eye.take();
        let stage = self.begins;
        let from = self.state.factors.clone();
        let to = Factors {
            comes: 1.0,
            ..from.clone()
        };
        self.learns = true;
        let ended = self.stage(stage, &from, &to)?;
        // The stage itself stood still.
        for h in self.record.history.iter_mut().skip(1) {
            h.at.part = 0.0;
        }
        self.eye = eye;
        Ok(match ended {
            None => None,
            Some((_, Early::Limit(cause))) => {
                self.record.keep(&self.state);
                Some(Ending::Limit(Limit {
                    cause,
                    at: Reached { stage, part: 0.0 },
                    stage: self.ready.study.stages[stage].name.clone(),
                    spread: self.record.last().spread,
                    moving: self.record.moving,
                }))
            }
            Some(_) => Some(Ending::Stopped),
        })
    }

    /// Goes from one set of factors to another. Gives the part reached when
    /// it ends early.
    fn stage(
        &mut self,
        stage: usize,
        from: &Factors,
        to: &Factors,
    ) -> Result<Option<(f64, Early)>, NonlinearError> {
        let mut control = self.ready.study.control;
        let creeps = to.hours > from.hours && self.ready.creeps();
        let growth = if creeps {
            control.first = control.first.min(FIRST_CREEP);
            control.smallest = control.smallest.min(LEAST_CREEP);
            GROWTH_CREEP
        } else {
            GROWTH
        };
        if self.calm.is_some() {
            control.smallest = control.smallest.min(LEAST);
        }
        let (mut size, largest) = if self.ready.is_same_any_way() {
            (1.0, 1.0)
        } else {
            (control.first, control.largest)
        };
        let mut reached = 0.0;
        // The last step of this stage and its size, to guess the next from.
        let mut last: Option<(Vec<f64>, f64)> = None;
        // Where plastic flow made a step fail: the limit is before or near it.
        let mut wall: Option<f64> = None;
        let mut done = 0.0;
        let usual = if creeps || self.calm.is_some() {
            TRIES_SLOW
        } else {
            TRIES
        };
        let most = tries(usual, largest);
        let mut tried = 0;
        while reached < 1.0 {
            if tried == most {
                let cause = Cause::Slow { tries: tried };
                return Ok(Some((reached, Early::Limit(cause))));
            }
            tried += 1;
            let turned = self
                .ready
                .meet_again(&self.state.u, &mut self.state.past, false)?;
            if turned > TURN && done > 0.0 {
                size = size.min(done * TURN / turned).max(control.smallest);
            }
            if let Some(wall) = wall {
                size = size.min(0.5 * (wall - reached)).max(control.smallest);
            }
            // No crumb is left for a step of its own.
            let aim = if reached + CRUMB * size >= 1.0 {
                1.0
            } else {
                reached + size
            };
            let factors = between(from, to, aim);
            let guess = last.as_ref().map(|(step, was)| {
                let grow = (aim - reached) / was;
                (self.state.q.iter().zip(step))
                    .map(|(q, d)| q + grow * d)
                    .collect()
            });
            let guessed = guess.is_some();
            let place = [reached, aim];
            self.brake(aim - reached);
            let result = self.step(stage, place, &factors, guess, control.smallest);
            let far = result.as_ref().map_or(0.0, |b| self.slid(b));
            match result {
                // The guess is as good for a part of the way.
                Ok(_) if far > TOO_FAR && aim - reached > CRUMB * control.smallest => {
                    size = ((aim - reached) / far).max(control.smallest);
                }
                Ok(balanced) => {
                    let step = (balanced.state.q.iter().zip(&self.state.q))
                        .map(|(a, b)| a - b)
                        .collect();
                    last = Some((step, aim - reached));
                    done = aim - reached;
                    reached = aim;
                    wall = wall.filter(|w| *w > reached + 1e-12);
                    size = match balanced.effort {
                        n if n <= EASY => (growth * done).min(largest).max(size.min(largest)),
                        n if n < HARD => done,
                        _ => 0.7 * done,
                    };
                    if far > 0.0 {
                        size = size.min(done / far);
                    }
                    size = size.max(control.smallest);
                    let part = reached;
                    self.take(Reached { stage, part }, balanced);
                    let ready = self.ready;
                    let seen = self.eye.as_mut().filter(|_| reached < 1.0);
                    if let Some(why) = seen.and_then(|eye| eye.look(ready, &self.state)) {
                        return Ok(Some((reached, Early::Worn(why))));
                    }
                }
                Err(Failed::Stopped) => return Ok(Some((reached, Early::Stopped))),
                Err(Failed::TooLarge(n)) => return Err(SolveError::TooLarge(n).into()),
                // The guess may have been the fault.
                Err(_) if guessed => last = None,
                Err(failed) => {
                    let tried = aim - reached;
                    if tried <= CRUMB * control.smallest {
                        return Ok(Some((reached, Early::Limit(self.cause(failed)))));
                    }
                    size = (failed.share() * tried).max(control.smallest);
                    // A drag leads on where flow cuts through.
                    if self.flows() && self.calm.is_none() {
                        wall = Some(aim);
                    }
                }
            }
        }
        if let Some(ended) = self.settle(stage, to, done)? {
            return Ok(Some(ended));
        }
        self.end_of_stage(stage, to)
    }

    /// How far the faces slid in a step, or parts of a body came together,
    /// against what is allowed. With small
    /// displacements they are never met again, and it does not count.
    fn slid(&self, balanced: &Balanced) -> f64 {
        if !self.ready.study.large {
            return 0.0;
        }
        let (state, meeting) = (&balanced.state, self.ready.meeting());
        let slid = meeting.touching.slid(&state.u, &state.past.touches) / SLIDE;
        slid.max(meeting.touching.neared(&state.u, &meeting.at) / NEARED)
    }

    /// With large displacements the last step pushed along the directions of
    /// its start. The faces are met once more and balanced where they are;
    /// what slid goes on doing so, since nothing drives it now: starting to
    /// hold instead, node by node, it finds no balance.
    fn end_of_stage(
        &mut self,
        stage: usize,
        at: &Factors,
    ) -> Result<Option<(f64, Early)>, NonlinearError> {
        if !self.ready.study.large || self.ready.meeting().touching.is_empty_for_good() {
            return Ok(None);
        }
        self.ready
            .meet_again(&self.state.u, &mut self.state.past, true)?;
        let smallest = self.ready.study.control.smallest;
        match self.step(stage, [1.0, 1.0], at, None, smallest) {
            Ok(balanced) => {
                self.take(Reached { stage, part: 1.0 }, balanced);
                Ok(None)
            }
            Err(Failed::Stopped) => Ok(Some((1.0, Early::Stopped))),
            Err(Failed::TooLarge(n)) => Err(SolveError::TooLarge(n).into()),
            Err(failed) => Ok(Some((1.0, Early::Limit(self.cause(failed))))),
        }
    }

    /// One step, refused when it strains a point too much at once or beyond
    /// its curve.
    pub fn step(
        &mut self,
        stage: usize,
        [reached, aim]: [f64; 2],
        factors: &Factors,
        guess: Option<Vec<f64>>,
        smallest: f64,
    ) -> Result<Balanced, Failed> {
        self.begin_anew();
        let step = self.record.history.len();
        let stopped = self.newton.stopped;
        let place = [reached, aim];
        let mut follow = telling(&mut *self.progress, stopped, stage, place, step);
        let solved = (self.newton).solve(&self.state, factors, guess, &mut follow);
        drop(follow);
        let balanced = solved.map_err(|f| self.failed(f))?;
        let control = &self.ready.study.control;
        let gained = most_gained(&self.state.memories, &balanced.state.memories);
        let hours = factors.hours - self.state.factors.hours;
        let off = self.creep_off(&balanced.state.memories, hours);
        let far = gained > control.strain || off > control.creep;
        let size = self.span.unwrap_or(aim - reached);
        if (gained + off).is_nan() || far && size > CRUMB * smallest {
            return Err(Failed::Strained);
        }
        match self.beyond(&balanced.state.memories) {
            Some([strain, last]) => Err(Failed::Beyond { strain, last }),
            None => Ok(balanced),
        }
    }

    /// Before a step: metal that flowed in the last one counts its strain from
    /// the shape it has now. A step that is tried again changes nothing more,
    /// and a kept state goes on in the same way.
    pub fn begin_anew(&mut self) {
        if !self.ready.study.large {
            return;
        }
        let State { u, memories, .. } = &mut self.state;
        for (solid, own) in self.ready.solids.iter().zip(memories) {
            solid.begin_anew(u, own);
        }
    }

    /// Takes a balanced step over.
    pub fn take(&mut self, at: Reached, balanced: Balanced) {
        self.book(&balanced);
        self.record.add(at, &self.state, &balanced);
        self.state = balanced.state;
        if self.ready.study.keep == Keep::All {
            self.record.keep(&self.state);
        }
    }

    /// How a stage ends that went no further than `reached`.
    pub fn ended(
        &self,
        reached: f64,
        failure: Failure,
    ) -> Result<Option<(f64, Early)>, NonlinearError> {
        match self.failed(failure) {
            Failed::Stopped => Ok(Some((reached, Early::Stopped))),
            Failed::TooLarge(n) => Err(SolveError::TooLarge(n).into()),
            failed => Ok(Some((reached, Early::Limit(self.cause(failed))))),
        }
    }

    /// How far the creep of a step may be off, against the largest elastic
    /// strain, and what dies away in it.
    fn creep_off(&self, after: &Memories, hours: f64) -> f64 {
        let bodies = self
            .ready
            .solids
            .iter()
            .zip(&self.state.memories)
            .zip(after);
        bodies
            .filter_map(|((s, was), now)| {
                if let Some(r) = s.law.relaxation() {
                    let died = DIED * relaxing::died(r, was, hours);
                    return Some(kangal_field::larger(
                        died,
                        relaxing::uneven(r, was, now, hours),
                    ));
                }
                let law = s.law.creep()?;
                Some(creep::misjudged(law, s.law.shear(), was, now, hours))
            })
            .fold(0.0, kangal_field::larger)
    }

    fn failed(&self, failure: Failure) -> Failed {
        match failure {
            Failure::Stopped => Failed::Stopped,
            Failure::TooLarge(n) => Failed::TooLarge(n),
            Failure::Soft => Failed::Soft,
            Failure::NoBalance(left) => Failed::NoBalance(left),
            Failure::Distorted(d) => {
                let (body, at) = (d.body, self.ready.solids[d.body].middle(d.element));
                match d.fault {
                    Some(fault) => Failed::Law { body, at, fault },
                    None => Failed::Distorted { body, at },
                }
            }
        }
    }

    /// The largest plastic strain past the end of a curve that says no more,
    /// and that end.
    fn beyond(&self, memories: &Memories) -> Option<[f64; 2]> {
        let mut worst: Option<[f64; 2]> = None;
        for (solid, own) in self.ready.solids.iter().zip(memories) {
            let Some(last) = solid.law.hardening().and_then(|h| h.last_strain()) else {
                continue;
            };
            let most = own.iter().map(|m| m.gathered).fold(0.0, f64::max);
            if most > last && worst.is_none_or(|w| most - last > w[0] - w[1]) {
                worst = Some([most, last]);
            }
        }
        worst
    }

    /// Does plastic flow go on in more than a corner?
    fn flows(&self) -> bool {
        self.record.last().spread.yielding > FLOWS
    }

    pub fn cause(&self, failed: Failed) -> Cause {
        match failed {
            Failed::Beyond { strain, last } => Cause::BeyondCurve { strain, last },
            Failed::Law { body, at, fault } => Cause::Law { body, at, fault },
            _ if self.flows() => Cause::Collapse,
            Failed::Soft => Cause::Unstable,
            Failed::Distorted { body, at } => Cause::Distorted { body, at },
            Failed::NoBalance(left) => Cause::NoBalance {
                left,
                most: self.newton.unsettled,
            },
            Failed::Strained => Cause::Collapse,
            Failed::Stopped | Failed::TooLarge(_) => unreachable!("handled by the stage"),
        }
    }
}

/// Tells the progress of a step; `false` when it is to end.
pub(super) fn telling<'p>(
    progress: &'p mut dyn FnMut(&Progress) -> bool,
    stopped: &'p dyn Fn() -> bool,
    stage: usize,
    [reached, aim]: [f64; 2],
    step: usize,
) -> impl FnMut(usize, Option<f64>) -> bool + 'p {
    move |iteration, left| {
        !stopped()
            && progress(&Progress {
                stage,
                reached,
                aim,
                step,
                iteration,
                left,
            })
    }
}

/// The factors at `part` of the way from one set to another.
pub(super) fn between(from: &Factors, to: &Factors, part: f64) -> Factors {
    // Exactly the aim at the end.
    let mix = |a: f64, b: f64| if part == 1.0 { b } else { a + part * (b - a) };
    Factors {
        loads: (from.loads.iter().zip(&to.loads))
            .map(|(a, b)| mix(*a, *b))
            .collect(),
        moved: mix(from.moved, to.moved),
        hours: mix(from.hours, to.hours),
        comes: mix(from.comes, to.comes),
        eased: mix(from.eased, to.eased),
        pulling: (to.pulling.as_ref()).map(|p| Pulling {
            part,
            to: p.to.clone(),
        }),
    }
}

/// The most plastic strain a point has more than before.
pub(super) fn most_gained(before: &Memories, after: &Memories) -> f64 {
    let points = before.iter().flatten().zip(after.iter().flatten());
    points
        .map(|(a, b)| b.gathered - a.gathered)
        .fold(0.0, kangal_field::larger)
}

impl Ready<'_> {
    /// Is the end of a stage the same whatever the steps, and nobody asks for
    /// what lies between? So it is with elastic bodies whose answer rises
    /// evenly, and also where smooth faces part: what touches follows from
    /// the loads alone. With those the way between is a curve, which has to be
    /// gone in steps when every one is to be kept.
    fn is_same_any_way(&self) -> bool {
        let elastic = |l: &Law| matches!(l, Law::Elastic { .. });
        let smooth =
            |c: &Contact| c.law == ContactLaw::Smooth && c.wear.is_none() && c.fluid.is_none();
        let contacts = &self.study.model.contacts;
        !self.study.large
            && self.study.laws.iter().all(elastic)
            && (contacts.is_empty()
                || (contacts.iter().all(smooth) && self.study.keep == Keep::Ends))
    }

    fn creeps(&self) -> bool {
        self.study.laws.iter().any(Law::takes_time)
    }

    /// Without load.
    fn untouched(&self) -> State {
        let free = self.equations().unknowns();
        State {
            factors: Factors {
                loads: vec![0.0; self.sets.len()],
                eased: if self.study.eased { 0.0 } else { 1.0 },
                ..Factors::default()
            },
            q: vec![0.0; free],
            u: vec![0.0; self.layout.freedoms()],
            memories: (self.solids.iter())
                .map(|s| vec![Memory::NEW; s.count()])
                .collect(),
            past: self.untouched_joints(),
        }
    }

    /// Refuses a model that can move without strain: its equations do not
    /// give back a motion from the forces it needs.
    pub fn refuse_loose(&self, stopped: &dyn Fn() -> bool) -> Result<(), NonlinearError> {
        if self.equations().unknowns() == 0 {
            return Ok(());
        }
        self.refuse_loose_at(&self.untouched(), stopped)
    }

    /// The same in the state a leg begins with.
    pub fn refuse_loose_at(
        &self,
        state: &State,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), NonlinearError> {
        if self.equations().unknowns() == 0 {
            return Ok(());
        }
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let wanted: Vec<f64> = (0..self.equations().unknowns())
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5
            })
            .collect();
        let along = self.equations().expand(&wanted);
        let ask = Ask {
            large: self.study.large,
            stiffness: true,
            stressed: self.stand.born.base.is_empty(),
            hours: 0.0,
        };
        let forces = (self.forces(
            &state.u,
            &state.factors,
            &state.memories,
            &state.past,
            ask,
            Some(&along),
        ))
        .map_err(|_| NonlinearError::Loose)?;
        let k = forces.matrix.expect("asked for");
        let factor = match Joined::new(&self.equations(), &k, &forces.rooms, stopped) {
            Err(SolveError::NotPositiveDefinite) => return Err(NonlinearError::Loose),
            other => other?,
        };
        let found = factor.solve(&self.equations().gather(&forces.drag))?;
        let size = |v: &mut dyn Iterator<Item = f64>| v.map(|x| x * x).sum::<f64>().sqrt();
        let off = size(&mut found.iter().zip(&wanted).map(|(a, b)| a - b));
        if off <= LOOSE * size(&mut wanted.iter().copied()) {
            Ok(())
        } else {
            Err(NonlinearError::Loose)
        }
    }
}
