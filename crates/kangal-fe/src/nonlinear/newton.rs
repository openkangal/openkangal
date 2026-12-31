// SPDX-License-Identifier: AGPL-3.0-or-later
//! One step brought into balance: Newton's method with a line search.
//! Design: `docs/design/nonlinear.md`, "A step".

use super::element::Ask;
use super::forces::{Distorted, Factors, Forces, Memories};
use super::inertia::Inertia;
use super::joints::Past;
use super::reuse::Reuse;
use super::rooms::{self, Joined};
use super::setup::Ready;
use super::turning::made_right;
use kangal_linsolve::SolveError;

/// Below this part of the accepted remainder a state is in balance whatever
/// the last correction was.
const SURELY: f64 = 1e-3;
/// The smallest motion a correction is measured by, as a part of the whole way.
const STOOD: f64 = 1e-3;
/// From this iteration on the remainder must have fallen by a half over the
/// last few: how far back is looked. A body that moves far first gathers
/// stretch and lets it go again, which takes longer.
const PATIENCE: usize = 6;
const LOOK_BACK: usize = 3;
const PATIENCE_FAR: usize = 9;
const LOOK_BACK_FAR: usize = 4;
/// The work of the remainder along a correction may keep this part.
const KEPT: f64 = 0.8;
const SEARCHES: usize = 4;
/// With faces that can part the remainder is measured by the forces that act,
/// but these count at least this part of the largest ones in the bodies: where
/// nothing acts, rounding is still left.
const FAINT: f64 = 1e-6;
/// The most looks at what touches in one step, while the same glue holds.
const ROUNDS: usize = 30;
/// How often glue may give way in one step.
const PEELING: usize = 200;
/// How often a fluid may go further in one step.
const ENTERING: usize = 200;

/// A state in balance.
#[derive(Clone)]
pub(super) struct State {
    pub factors: Factors,
    /// The unknowns, and all freedoms.
    pub q: Vec<f64>,
    pub u: Vec<f64>,
    pub memories: Memories,
    pub past: Past,
}

pub(super) struct Balanced {
    pub state: State,
    pub forces: Forces,
    pub iterations: usize,
    /// The iterations for each look at what touches: how hard the step was.
    pub effort: usize,
    pub left: f64,
}

/// Why a step did not come into balance.
#[derive(Clone, Copy, Debug)]
pub(super) enum Failure {
    Stopped,
    TooLarge(usize),
    /// The stiffness is not positive in every motion.
    Soft,
    Distorted(Distorted),
    NoBalance(f64),
}

impl From<Distorted> for Failure {
    fn from(d: Distorted) -> Self {
        Failure::Distorted(d)
    }
}

impl From<SolveError> for Failure {
    fn from(e: SolveError) -> Self {
        match e {
            SolveError::Stopped => Failure::Stopped,
            SolveError::TooLarge(n) => Failure::TooLarge(n),
            _ => Failure::Soft,
        }
    }
}

pub(super) fn norm(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

pub(super) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// Follows an iteration: its number and the remainder; `false` ends it.
pub(super) type Follow<'a> = &'a mut dyn FnMut(usize, Option<f64>) -> bool;

/// Brings the model from one state into balance under other factors.
pub(super) struct Newton<'a> {
    pub ready: &'a Ready<'a>,
    pub stopped: &'a dyn Fn() -> bool,
    /// The largest forces met in the study: what a remainder is measured by.
    pub scale: f64,
    pub reuse: Reuse,
    /// In a step in time what the mass does.
    pub inertia: Option<Inertia<'a>>,
    /// The body and the place where most force was left when no balance was
    /// found the last time.
    pub unsettled: Option<(usize, [f64; 3])>,
}

/// The state being worked on.
struct Trial<'a> {
    start: &'a State,
    aim: &'a Factors,
    q: Vec<f64>,
    u: Vec<f64>,
    past: Past,
}

impl Trial<'_> {
    fn hours(&self) -> f64 {
        self.aim.hours - self.start.factors.hours
    }
}

impl Newton<'_> {
    fn met(&mut self, forces: &Forces) {
        let all = [
            &forces.inner,
            &forces.outer,
            &forces.joints,
            &forces.inertia,
        ];
        self.scale = all.iter().fold(self.scale, |m, v| m.max(norm(v)));
    }

    /// The forces `free` left over against the largest ones met. Where faces
    /// can part they are held, as in the static contact, against what acts now
    /// on the unknowns, loads and pushes of the faces: forces that a moved
    /// support asks for can be large where nothing resists, and a light push
    /// would pass for balanced beside them.
    pub(super) fn rest(&mut self, forces: &Forces, free: &[f64]) -> f64 {
        self.met(forces);
        let scale = if self.ready.meeting().touching.is_empty_for_good() {
            self.scale
        } else {
            let equations = self.ready.equations();
            let acts = |v: &Vec<f64>| norm(&equations.gather(v));
            (acts(&forces.outer).max(acts(&forces.joints))).max(FAINT * self.scale)
        };
        norm(free) / scale.max(f64::MIN_POSITIVE)
    }

    /// No balance was found: `free` is what is left of the forces on the
    /// unknowns, `rest` its measure.
    pub(super) fn no_balance(&mut self, free: &[f64], rest: f64) -> Failure {
        let left = self.ready.equations().expand(free);
        self.unsettled = largest_of(&left, self.ready);
        Failure::NoBalance(rest)
    }

    pub(super) fn ask(&self, stiffness: bool, stressed: bool, hours: f64) -> Ask {
        Ask {
            large: self.ready.study.large,
            stiffness,
            stressed,
            hours: hours + self.inertia.as_ref().map_or(0.0, |i| i.hours),
        }
    }

    /// All freedoms from the unknowns.
    pub(super) fn all(&self, q: &[f64], moved: f64) -> Vec<f64> {
        let mut u = self.ready.equations().expand(q);
        let born = &self.ready.stand.born;
        let moved = moved - born.moved;
        for (u, g) in u.iter_mut().zip(self.ready.transform.constants()) {
            *u += moved * g;
        }
        u.iter_mut().zip(&born.base).for_each(|(u, b)| *u += b);
        u
    }

    fn at(&self, trial: &Trial, stiffness: bool) -> Result<Forces, Distorted> {
        let ask = self.ask(stiffness, true, trial.hours());
        let before = &trial.start.memories;
        self.forces(&trial.u, trial.aim, before, &trial.past, ask, None)
    }

    /// [`Ready::forces`] with those of the mass.
    fn forces(
        &self,
        u: &[f64],
        aim: &Factors,
        before: &Memories,
        past: &Past,
        ask: Ask,
        along: Option<&[f64]>,
    ) -> Result<Forces, Distorted> {
        let mut out = self.ready.forces(u, aim, before, past, ask, along)?;
        if let Some(inertia) = &self.inertia {
            inertia.act(&self.ready.equations(), u, along, &mut out);
        }
        Ok(out)
    }

    /// The forces of the start under the new loads, with those that the
    /// motion of the supports brings if everything else keeps its place.
    fn first(
        &self,
        start: &State,
        aim: &Factors,
        past: &Past,
    ) -> Result<(Forces, Vec<f64>), Distorted> {
        let by = aim.moved - start.factors.moved;
        let shift: Vec<f64> = (self.ready.transform.constants().iter())
            .map(|g| by * g)
            .collect();
        let ask = self.ask(true, true, aim.hours - start.factors.hours);
        let before = &start.memories;
        let forces = self.forces(&start.u, aim, before, past, ask, Some(&shift))?;
        let mut left = forces.left();
        left.iter_mut().zip(&forces.drag).for_each(|(l, d)| *l -= d);
        let pull = self.ready.equations().gather(&left);
        Ok((forces, pull))
    }

    /// A factor of the stiffness at `trial`; without the part of the stress
    /// when that makes it unstable (`true`).
    fn factor(&self, trial: &Trial, forces: &Forces) -> Result<(Joined, bool), Failure> {
        let k = forces.matrix.as_ref().expect("asked for");
        let equations = self.ready.equations();
        match Joined::new(&equations, k, &forces.rooms, self.stopped) {
            Err(SolveError::NotPositiveDefinite) if self.ready.study.large => {
                let ask = self.ask(true, false, trial.hours());
                let before = &trial.start.memories;
                let bare = self.forces(&trial.u, trial.aim, before, &trial.past, ask, None)?;
                let own = bare.matrix.expect("asked for");
                let mut near = Joined::new(&equations, &own, &forces.rooms, self.stopped)?;
                let firm = near.has_rooms() && near.stand_for(k.clone())?;
                Ok((near, !firm))
            }
            other => Ok((other?, false)),
        }
    }

    /// The correction `step` of the symmetric stiffness with what the loads
    /// that turn along do.
    fn turned(&self, factor: &Joined, forces: &Forces, step: &[f64]) -> Result<Vec<f64>, Failure> {
        let equations = self.ready.equations();
        let whole = |terms: &[(u32, f64)]| {
            let mut all = vec![0.0; forces.outer.len()];
            terms.iter().for_each(|&(i, v)| all[i as usize] += v);
            equations.gather(&all)
        };
        let outs = forces.columns.iter().map(|c| factor.solve(&whole(&c.out)));
        let outs = outs.collect::<Result<Vec<_>, _>>()?;
        let by: Vec<_> = forces.columns.iter().map(|c| whole(&c.by)).collect();
        made_right(step, &outs, &by).ok_or(Failure::Soft)
    }

    /// The change of the unknowns under the remainder `free`; `true` when the
    /// stiffness had to go without the part of the stress. With large
    /// displacements every stiffness is factorised, since that is what tells
    /// that a state has become unstable.
    fn correction(
        &mut self,
        trial: &Trial,
        forces: &Forces,
        free: &[f64],
    ) -> Result<(Vec<f64>, bool), Failure> {
        if self.ready.study.large {
            let (factor, soft) = self.factor(trial, forces)?;
            let step = factor.solve(free)?;
            // Without the part of the stress the turning of loads is left out
            // too.
            return Ok(match soft || forces.columns.is_empty() {
                true => (step, soft),
                false => (self.turned(&factor, forces, &step)?, false),
            });
        }
        let k = forces.matrix.as_ref().expect("asked for");
        let mass = self.inertia.as_ref().map_or(0.0, |i| i.stiff);
        if let Some(step) = self.reuse.solve(k, mass, free, self.stopped)? {
            return Ok((step, false));
        }
        let (factor, soft) = self.factor(trial, forces)?;
        let step = factor.solve(free)?;
        let worth = self.ready.equations().worth();
        self.reuse.keep(factor.alone(), mass, worth);
        Ok((step, soft))
    }

    /// Balances the model under `aim`. `guess` is where the unknowns may be
    /// expected; without it the first correction starts from `start`.
    pub fn solve(
        &mut self,
        start: &State,
        aim: &Factors,
        guess: Option<Vec<f64>>,
        follow: Follow,
    ) -> Result<Balanced, Failure> {
        self.unsettled = None;
        let control = &self.ready.study.control;
        let mut iterations = 0;
        if !follow(1, None) {
            return Err(Failure::Stopped);
        }
        let mut trial = Trial {
            start,
            aim,
            q: start.q.clone(),
            u: Vec::new(),
            past: start.past.clone(),
        };
        let filled = &mut trial.past.rooms;
        self.ready.begin_filling(&start.factors, aim, filled);
        let meeting = self.ready.meeting();
        let touching = &meeting.touching;
        touching.ease(aim.eased);
        touching.flood(&mut trial.past.touches, &aim.loads);
        let far = self.ready.study.large || !touching.is_empty();
        // Looks at what touches, all and since glue last gave way.
        let (mut looks, mut round, mut peeled, mut entered) = (0, 0, 0, 0);
        // The last correction and the largest one that would do.
        let mut change = f64::INFINITY;
        let mut soft = false;
        match guess {
            Some(q) => trial.q = q,
            None => {
                trial.u = start.u.clone();
                let (forces, pull) = self.first(start, aim, &trial.past)?;
                // A warm body that may grow has no forces at all in the end:
                // those that would hold it are what the rest is small against.
                self.met(&forces);
                let (step, _) = self.correction(&trial, &forces, &pull)?;
                trial.q.iter_mut().zip(&step).for_each(|(q, d)| *q += d);
                iterations = 1;
            }
        }
        trial.u = self.all(&trial.q, aim.moved);
        let mut forces = self.at(&trial, true)?;
        let mut history: Vec<f64> = Vec::new();
        loop {
            let left = forces.left();
            let free = self.ready.equations().gather(&left);
            let rest = self.rest(&forces, &free);
            if !rest.is_finite() {
                return Err(Failure::NoBalance(f64::INFINITY));
            }
            // A step that only looks again hardly moves anything: there the whole
            // way since the beginning counts.
            let moved = f64::max(distance(&trial.u, &start.u), STOOD * norm(&trial.u));
            if rest <= SURELY * control.force
                || (rest <= control.force && change <= control.motion * moved)
            {
                // A state that only stands because nothing pushes it over.
                if soft && matches!(self.factor(&trial, &forces)?, (_, true)) {
                    return Err(Failure::Soft);
                }
                // The state is one of the present multipliers; it is the last
                // when they need no change.
                if !touching.is_empty()
                    && !touching.remember(&trial.u, &mut trial.past.touches, round)
                {
                    round += 1;
                    looks += 1;
                    if round >= ROUNDS {
                        return Err(Failure::NoBalance(rest));
                    }
                    history.clear();
                    change = f64::INFINITY;
                    forces = self.at(&trial, true)?;
                    continue;
                }
                // Glue that was led too far lets go, and the rest takes over.
                if touching.peel(&trial.u, &mut trial.past.touches) {
                    peeled += 1;
                    looks += 1;
                    if peeled > PEELING {
                        return Err(Failure::NoBalance(rest));
                    }
                    round = 0;
                    history.clear();
                    change = f64::INFINITY;
                    forces = self.at(&trial, true)?;
                    continue;
                }
                // A fluid goes on as long as it finds places pressed less.
                if touching.enter(&mut trial.past.touches, &aim.loads) {
                    entered += 1;
                    looks += 1;
                    if entered > ENTERING {
                        return Err(Failure::NoBalance(rest));
                    }
                    round = 0;
                    history.clear();
                    change = f64::INFINITY;
                    forces = self.at(&trial, true)?;
                    continue;
                }
                (self.ready.joints).keep(touching, &trial.u, aim, &mut trial.past);
                rooms::shut(&forces.rooms, &mut trial.past.rooms);
                return Ok(Balanced {
                    state: State {
                        factors: aim.clone(),
                        q: trial.q,
                        u: trial.u,
                        memories: forces.memories.clone(),
                        past: trial.past,
                    },
                    forces,
                    iterations: iterations.max(1),
                    effort: iterations / (looks + 1),
                    left: rest,
                });
            }
            history.push(rest);
            let (patience, back) = if far {
                (PATIENCE_FAR, LOOK_BACK_FAR)
            } else {
                (PATIENCE, LOOK_BACK)
            };
            let slow = history.len() >= patience && rest > 0.5 * history[history.len() - 1 - back];
            if iterations >= control.iterations * (looks + 1) || slow {
                // Without a firm stiffness there is nothing to settle on.
                return Err(if soft {
                    Failure::Soft
                } else {
                    self.no_balance(&free, rest)
                });
            }
            iterations += 1;
            if !follow(iterations, Some(rest)) {
                return Err(Failure::Stopped);
            }
            let (step, unstable) = self.correction(&trial, &forces, &free)?;
            soft = unstable;
            let was = trial.u.clone();
            forces = self.search(&mut trial, &step, dot(&free, &step))?;
            change = distance(&trial.u, &was);
        }
    }

    /// Goes along `step`: all of it when that takes most of the remainder
    /// away, else to where the remainder does no work along it. `work` is
    /// what it does at the start.
    fn search(&self, trial: &mut Trial, step: &[f64], work: f64) -> Result<Forces, Failure> {
        let from = trial.q.clone();
        let place = |trial: &mut Trial, part: f64| {
            trial.q = from.iter().zip(step).map(|(q, d)| q + part * d).collect();
            trial.u = self.all(&trial.q, trial.aim.moved);
        };
        let along =
            |forces: &Forces| dot(&self.ready.equations().gather(&forces.left()), step) / work;
        let mut part = 1.0;
        place(trial, part);
        let mut whole = self.at(trial, true);
        // Elements must not turn inside out on the way.
        while whole.is_err() && part > 0.05 {
            part *= 0.4;
            place(trial, part);
            whole = self.at(trial, true);
        }
        let whole = whole?;
        let mut value = along(&whole);
        if work <= 0.0 || (value.is_finite() && value.abs() <= KEPT) {
            return Ok(whole);
        }
        // The work is 1 at the start and `value` at `part`: false position
        // with halving, between two ends of unlike sign.
        let (mut low, mut at_low, mut high) = (0.0, 1.0, None);
        let mut best = (value.abs(), part);
        for _ in 0..SEARCHES {
            if value > 0.0 {
                (low, at_low) = (part, value);
            } else {
                high = Some((part, value));
            }
            let next = match high {
                Some((high, at_high)) if at_high.is_finite() => {
                    let cut = low + (high - low) * at_low / (at_low - at_high);
                    let width = high - low;
                    cut.clamp(low + 0.1 * width, high - 0.1 * width)
                }
                Some((high, _)) => 0.5 * (low + high),
                // Still pushing ahead: further, but not far.
                None if part < 2.0 => 1.6 * part,
                None => break,
            };
            part = next;
            place(trial, part);
            value = match self.at(trial, false) {
                Ok(forces) => along(&forces),
                Err(_) => f64::NEG_INFINITY,
            };
            if value.abs() < best.0 {
                best = (value.abs(), part);
            }
            if value.abs() <= 0.5 {
                break;
            }
        }
        place(trial, best.1);
        Ok(self.at(trial, true)?)
    }
}

/// The body and the place of the node with the largest of the forces `left`.
fn largest_of(left: &[f64], ready: &Ready) -> Option<(usize, [f64; 3])> {
    let mut most: Option<(f64, usize, [f64; 3])> = None;
    for body in 0..ready.meshes.len() {
        let own = ready.layout.of_body(body);
        let places = ready.places[own.clone()].chunks_exact(3);
        for (f, p) in left[own].chunks_exact(3).zip(places) {
            let size = norm(f);
            if size > most.map_or(0.0, |m| m.0) {
                most = Some((size, body, [p[0], p[1], p[2]]));
            }
        }
    }
    most.map(|(_, body, at)| (body, at))
}

pub(super) fn distance(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        .sqrt()
}
