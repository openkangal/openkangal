// SPDX-License-Identifier: AGPL-3.0-or-later
//! The steps in time: the method of Hilber, Hughes and Taylor (1977) on that
//! of Newmark, its step chosen by the error of each (Zienkiewicz and Xie
//! 1991). Design: `docs/design/nonlinear.md`, "Motion".

use super::super::element::Ask;
use super::super::forces::Forces;
use super::super::inertia::{Inertia, Masses};
use super::super::newton::{dot, Balanced, State};
use super::super::rooms;
use super::super::setup::Ready;
use super::super::steps::{tries, Failed, Way};
use super::super::{Cause, Ending, Limit, NonlinearError, Outcome, Reached, Study, Watch};
use super::clock::Clock;
use super::result::{MotionOutcome, MotionPoint, Work};
use super::Motion;
use kangal_linsolve::SolveError;

/// No step is shorter than this part of the time.
const SHORTEST: f64 = 1e-8;
/// The most tries of a motion in crumbs of steps; more when its longest step is typed
/// so short that it needs them. A stiff body that shakes too little to matter is
/// otherwise followed for hours.
const TRIES: usize = 5000;
/// A step below this part of the longest is a crumb. Longer ones are not counted: they
/// come to the end by themselves, and a hundred swings may need many thousand of them.
const SHORT: f64 = 0.02;
/// The first step, as a part of the longest.
const FIRST: f64 = 0.01;
/// The part of the first step after which a jump of the forces is taken to
/// have become a change of speed.
const AT_ONCE: f64 = 1e-3;

/// Computes the static start and the motion. `Err` only for a study that
/// cannot begin.
pub fn run(
    study: &Study,
    motion: &Motion,
    watch: &mut Watch,
) -> Result<MotionOutcome, NonlinearError> {
    check(study, motion)?;
    let ready = Ready::new(study, watch.memory, watch.stopped)?;
    let masses = Masses::new(&ready, &motion.densities)?;
    let mut way = Way::new(&ready, watch);
    let mut ending = Ending::Complete;
    if !study.stages.is_empty() {
        ready.refuse_loose(way.newton.stopped)?;
        ending = way.go()?;
    }
    let mut run = Run {
        clock: Clock::new(motion, way.state.factors.clone())?,
        speeds: vec![Vec::new(); way.record.kept.len()],
        way,
        motion,
        masses: &masses,
        points: Vec::new(),
        v: ready.speeds(motion),
        a: Vec::new(),
        g: Vec::new(),
        outside: Outside::default(),
    };
    if ending == Ending::Complete {
        ending = run.go()?;
    }
    let record = run.way.record;
    let zero = |b: usize| vec![0.0; ready.layout.of_body(b).len()];
    let bodies = 0..ready.solids.len();
    let velocities = (run.speeds.into_iter())
        .map(|v| match v.is_empty() {
            true => bodies.clone().map(&zero).collect(),
            false => v,
        })
        .collect();
    let points = run.points;
    Ok(MotionOutcome {
        outcome: Outcome {
            history: record.history,
            kept: record.kept,
            ending,
            meshes: ready.meshes.clone(),
            ties: ready.ties.clone(),
            paused: None,
            righted: Vec::new(),
        },
        points,
        velocities,
    })
}

fn check(study: &Study, motion: &Motion) -> Result<(), NonlinearError> {
    let positive = |v: f64| v > 0.0 && v.is_finite();
    let bodies = study.model.bodies.len();
    let sound = positive(motion.end)
        && positive(motion.error)
        && motion.longest.is_none_or(positive)
        && motion.damping >= 0.0
        && motion.damping.is_finite()
        && (0.0..=1.0 / 3.0).contains(&motion.calming);
    if !sound {
        return Err(NonlinearError::Input(
            "a setting of the motion is not usable",
        ));
    }
    if motion.densities.len() != bodies || !motion.densities.iter().all(|d| positive(*d)) {
        return Err(NonlinearError::Input(
            "every body needs a density above zero",
        ));
    }
    let speeds = &motion.velocities;
    if !(speeds.is_empty() || speeds.len() == bodies)
        || !speeds.iter().flatten().all(|v| v.is_finite())
    {
        return Err(NonlinearError::Input("every body needs a speed"));
    }
    check_together(study)?;
    rooms::check_over_time(study, &motion.loads)
}

/// What a static case can do and a motion cannot.
fn check_together(study: &Study) -> Result<(), NonlinearError> {
    let model = study.model;
    let what = if !study.there.is_empty() {
        "bodies and joints that come and go in a motion over time"
    } else if !model.contacts.is_empty() {
        "faces that can part in a motion over time; for blows take an impact"
    } else if !(model.bolts.is_empty() && model.springs.is_empty() && model.joints.is_empty()) {
        "bolts, springs, welds, connectors or struts in a motion over time"
    } else if model.bodies.iter().any(|b| b.floats) {
        "bodies that only a joint that can open holds, in a motion over time"
    } else if study.laws.iter().any(crate::nonlinear::Law::is_slow) {
        "creep or relaxation in a motion over time"
    } else if study.puts_right.is_some() {
        "elements put right in a motion over time"
    } else if study.drag.is_some() {
        "weak damping before a motion over time, which has a mass"
    } else if study.stages.iter().any(|s| s.follow.is_some()) {
        "a motion over time that begins on the way beyond the largest load"
    } else {
        return Ok(());
    };
    Err(NonlinearError::NotYet(what))
}

impl Ready<'_> {
    /// The speed of every freedom at the start; supports and ties hold.
    fn speeds(&self, motion: &Motion) -> Vec<f64> {
        let mut out = vec![0.0; self.layout.freedoms()];
        for (b, v) in motion.velocities.iter().enumerate() {
            for (i, o) in out[self.layout.of_body(b)].iter_mut().enumerate() {
                *o = v[i % 3];
            }
        }
        out
    }
}

struct Run<'a> {
    way: Way<'a>,
    motion: &'a Motion,
    masses: &'a Masses,
    clock: Clock<'a>,
    /// Speed and change of speed of all freedoms.
    v: Vec<f64>,
    a: Vec<f64>,
    /// The forces that wait for balance at the present time: strain less
    /// loads, beds and joints.
    g: Vec<f64>,
    outside: Outside,
    points: Vec<MotionPoint>,
    speeds: Vec<Vec<Vec<f64>>>,
}

/// The numbers of the method.
#[derive(Clone, Copy)]
struct Method {
    alpha: f64,
    beta: f64,
    gamma: f64,
}

impl Method {
    fn new(alpha: f64) -> Method {
        Method {
            alpha,
            beta: 0.25 * (1.0 + alpha).powi(2),
            gamma: 0.5 + alpha,
        }
    }
}

/// What does work from outside. Loads and beds are taken as they are, not as
/// what strain and mass need: between those the method leaves a little that
/// calms the vibrations, and it would pass for work of the loads.
#[derive(Default)]
struct Outside {
    /// Loads and beds.
    loads: Vec<f64>,
    /// The work of the supports when the factor of their motion grows by 1.
    supports: f64,
}

impl Outside {
    /// `along`: the motion of all freedoms when that factor grows by 1.
    fn of(f: &Forces, along: &[f64]) -> Outside {
        let loads: Vec<f64> = f.outer.iter().zip(&f.beds).map(|(o, b)| o + b).collect();
        let needed = f.inner.iter().zip(&f.inertia).map(|(i, m)| i - m);
        let held = needed.zip(&loads).map(|(n, l)| n - l);
        Outside {
            supports: held.zip(along).map(|(h, c)| h * c).sum(),
            loads,
        }
    }

    /// The work of both on the way from `before` to here.
    fn work(&self, before: &Outside, from: &State, to: &State) -> f64 {
        let both = self.loads.iter().zip(&before.loads).map(|(a, b)| a + b);
        let way = to.u.iter().zip(&from.u).map(|(a, b)| a - b);
        let loads: f64 = both.zip(way).map(|(f, d)| 0.5 * f * d).sum();
        let moved = to.factors.moved - from.factors.moved;
        loads + 0.5 * (self.supports + before.supports) * moved
    }
}

/// `inner - outer - beds - joints`.
fn waiting(f: &Forces) -> Vec<f64> {
    let on = f.outer.iter().zip(&f.beds).zip(&f.joints);
    let each = f.inner.iter().zip(on);
    each.map(|(i, ((o, b), j))| i - o - b - j).collect()
}

impl Run<'_> {
    fn go(&mut self) -> Result<Ending, NonlinearError> {
        let end = self.motion.end;
        let longest = self.motion.longest.unwrap_or(end / 20.0).min(end);
        let shortest = SHORTEST * end;
        let mut size = FIRST * longest;
        let mut time = 0.0;
        self.start(size)?;
        let mut frames = 0usize;
        // The last step, to guess the next from.
        let mut last: Option<(Vec<f64>, f64)> = None;
        let most = tries(TRIES, longest / end);
        let (mut tried, mut crumbs) = (0, 0);
        while time < end {
            if crumbs == most {
                self.keep();
                let cause = Cause::Slow { tries: tried };
                return Ok(Ending::Limit(self.limit(time, cause)));
            }
            tried += 1;
            let corner = self.clock.corner(time);
            let aim = if time + 1.2 * size >= corner {
                corner
            } else {
                time + size
            };
            let step = aim - time;
            crumbs += usize::from(step < SHORT * longest);
            let q = &self.way.state.q;
            let guess = last.as_ref().map(|(way, was): &(Vec<f64>, f64)| {
                let each = q.iter().zip(way);
                each.map(|(q, d)| q + step / was * d).collect::<Vec<_>>()
            });
            let guessed = guess.is_some();
            match self.step(time, step, guess) {
                Ok(done) => {
                    let grow = (self.motion.error / done.error.max(1e-30)).cbrt();
                    if done.error > 2.0 * self.motion.error && step > 2.0 * shortest {
                        size = (0.9 * grow).clamp(0.2, 0.9) * step;
                        continue;
                    }
                    size = ((0.9 * grow).clamp(0.5, 1.5) * step).min(longest);
                    let own = done.balanced.state.q.iter().zip(&self.way.state.q);
                    last = Some((own.map(|(a, b)| a - b).collect(), step));
                    time = aim;
                    self.take(time, step, done);
                    if time >= frames as f64 * end / self.motion.frames.max(1) as f64 {
                        self.keep();
                        frames += 1;
                    }
                    if time < end && self.clock.jumps(time) {
                        let first = FIRST * longest;
                        self.settle(time, first)?;
                        size = size.min(first);
                        last = None;
                    }
                }
                Err(Failed::Stopped) => {
                    self.keep();
                    return Ok(Ending::Stopped);
                }
                Err(Failed::TooLarge(n)) => return Err(SolveError::TooLarge(n).into()),
                Err(_) if guessed => last = None,
                Err(failed) => {
                    size = 0.35 * step;
                    if size < shortest {
                        self.keep();
                        return Ok(Ending::Limit(self.limit(time, self.way.cause(failed))));
                    }
                }
            }
        }
        self.keep();
        Ok(Ending::Complete)
    }

    fn limit(&self, time: f64, cause: Cause) -> Limit {
        Limit {
            cause,
            at: Reached {
                stage: self.way.ready.study.stages.len(),
                part: time / self.motion.end,
            },
            stage: "Motion".into(),
            spread: self.way.record.last().spread,
            moving: self.way.record.moving,
        }
    }

    /// Finds the change of speed at time 0 and writes the first point down.
    fn start(&mut self, first: f64) -> Result<(), NonlinearError> {
        let ready = self.way.ready;
        // Freedoms that follow others do so in their speeds too: what the
        // mass makes of the speeds asked for, on the unknowns.
        if self.v.iter().any(|v| *v != 0.0) {
            let push = ready.equations().gather(&self.masses.times(&self.v));
            self.v = self.shaken(&push, first)?;
        }
        self.settle(0.0, first)?;
        let kinetic = 0.5 * dot(&self.v, &self.masses.times(&self.v));
        let last = self.way.record.last();
        let (elastic, plastic) = (last.elastic_energy, last.plastic_work);
        self.points.push(MotionPoint {
            time: 0.0,
            history: self.way.record.history.len() - 1,
            step: 0.0,
            work: Work {
                start: kinetic + elastic + plastic,
                kinetic,
                elastic,
                plastic,
                ..Work::default()
            },
            momentum: self.momentum(),
            watched: self.watched(),
        });
        Ok(())
    }

    /// Speed and change of speed after a jump of the factors or of the speed
    /// of the supports: what the forces out of balance make of the mass
    /// within a moment.
    fn settle(&mut self, time: f64, step: f64) -> Result<(), NonlinearError> {
        let ready = self.way.ready;
        let factors = &self.clock.factors(time, true);
        let more = self.clock.speed(time, true) - self.clock.speed(time, false);
        for (v, c) in self.v.iter_mut().zip(ready.transform.constants()) {
            *v += more * c;
        }
        let ask = Ask {
            large: ready.study.large,
            stiffness: false,
            stressed: true,
            hours: 0.0,
        };
        let state = &self.way.state;
        let mut forces = (ready.forces(&state.u, factors, &state.memories, &state.past, ask, None))
            .map_err(|_| NonlinearError::Input("the bodies cannot be used as they start"))?;
        self.g = waiting(&forces);
        let drag = self.masses.times(&self.v);
        let own = self.g.iter().zip(&drag);
        let left: Vec<f64> = own.map(|(g, m)| -g - self.motion.damping * m).collect();
        self.a = self.shaken(&ready.equations().gather(&left), step)?;
        let mass: Vec<f64> = (self.a.iter().zip(&self.v))
            .map(|(a, v)| a + self.motion.damping * v)
            .collect();
        forces.inertia = self.masses.times(&mass).iter().map(|f| -f).collect();
        self.outside = Outside::of(&forces, ready.transform.constants());
        Ok(())
    }

    /// `x` of `M x = push` on the unknowns, as all freedoms. The stiffness
    /// over a moment stands in where there is no mass.
    fn shaken(&self, push: &[f64], step: f64) -> Result<Vec<f64>, NonlinearError> {
        let ready = self.way.ready;
        if push.is_empty() {
            return Ok(vec![0.0; self.v.len()]);
        }
        let ask = Ask {
            large: ready.study.large,
            stiffness: true,
            stressed: false,
            hours: 0.0,
        };
        let state = &self.way.state;
        let forces = (ready.forces(
            &state.u,
            &state.factors,
            &state.memories,
            &state.past,
            ask,
            None,
        ))
        .map_err(|_| NonlinearError::Input("the bodies cannot be used as they start"))?;
        let mut k = forces.matrix.expect("asked for");
        let moment = (AT_ONCE * step).powi(2);
        self.masses.add(&ready.equations(), &mut k, 1.0 / moment);
        let factor = ready.equations().factor(&k, self.way.newton.stopped)?;
        let push: Vec<f64> = push.iter().map(|p| p / moment).collect();
        Ok(ready.equations().expand(&factor.solve(&push)?))
    }

    fn step(&mut self, time: f64, step: f64, guess: Option<Vec<f64>>) -> Result<Done, Failed> {
        let Method { alpha, beta, gamma } = Method::new(self.motion.calming);
        let damping = self.motion.damping;
        let kept = 1.0 - alpha;
        self.way.begin_anew();
        let from = self.way.state.u.clone();
        // u1 = u + h v + h² ((1/2 - beta) a + beta a1),
        // v1 = v + h ((1 - gamma) a + gamma a1), and balance:
        // M a1 + (1 - alpha) (g1 + c M v1) + alpha (g + c M v) = 0.
        let c = 1.0 / (beta * step * step);
        let speed = gamma / (beta * step);
        let each = self.v.iter().zip(&self.a);
        let held: Vec<f64> = each
            .map(|(v, a)| {
                let a1 = c * (-step * v - step * step * (0.5 - beta) * a);
                let v1 = v + step * ((1.0 - gamma) * a + gamma * a1);
                (a1 + damping * (kept * v1 + alpha * v)) / kept
            })
            .collect();
        let steady = self.masses.times(&held).into_iter().zip(&self.g);
        let steady = steady.map(|(m, g)| -m - alpha / kept * g).collect();
        self.way.newton.inertia = Some(Inertia {
            masses: self.masses,
            stiff: (c + damping * kept * speed) / kept,
            from: from.clone(),
            steady,
            hours: step / 3600.0,
        });
        let factors = self.clock.factors(time + step, false);
        let stage = self.way.ready.study.stages.len();
        let end = self.motion.end;
        let place = [time / end, (time + step) / end];
        let smallest = self.way.ready.study.control.smallest;
        let result = self.way.step(stage, place, &factors, guess, smallest);
        self.way.newton.inertia = None;
        let mut balanced = result?;
        let mut a = Vec::with_capacity(from.len());
        let mut v = Vec::with_capacity(from.len());
        let (mut error, mut far) = (0.0f64, 0.0f64);
        for (i, u1) in balanced.state.u.iter().enumerate() {
            let way = u1 - from[i];
            let (v0, a0) = (self.v[i], self.a[i]);
            let a1 = c * (way - step * v0 - step * step * (0.5 - beta) * a0);
            a.push(a1);
            v.push(v0 + step * ((1.0 - gamma) * a0 + gamma * a1));
            let off = (beta - 1.0 / 6.0).abs() * step * step * (a1 - a0).abs();
            error = kangal_field::larger(error, off);
            far = kangal_field::larger(far, way.abs());
        }
        if (error + far).is_nan() {
            return Err(Failed::NoBalance(f64::NAN));
        }
        // What the mass really does at the end, for the forces of supports.
        let drag: Vec<f64> = (a.iter().zip(&v)).map(|(a, v)| a + damping * v).collect();
        balanced.forces.inertia = self.masses.times(&drag).iter().map(|f| -f).collect();
        let error = if far > 0.0 {
            error / self.gone(far)
        } else {
            0.0
        };
        Ok(Done {
            balanced,
            v,
            a,
            error,
        })
    }

    /// How far anything has moved in a step or since the start.
    fn gone(&self, step: f64) -> f64 {
        let state = &self.way.state.u;
        state.iter().fold(step, |m, u| m.max(u.abs()))
    }

    /// Makes a step the present state and writes it down.
    fn take(&mut self, time: f64, step: f64, done: Done) {
        let Done { balanced, v, a, .. } = done;
        let along = self.way.ready.transform.constants();
        let outside = Outside::of(&balanced.forces, along);
        let part = Reached {
            stage: self.way.ready.study.stages.len(),
            part: time / self.motion.end,
        };
        self.way.record.add(part, &self.way.state, &balanced);
        let mut work = self.points[self.points.len() - 1].work;
        work.loads += outside.work(&self.outside, &self.way.state, &balanced.state);
        let speeds = self.masses.times(&v);
        let kinetic = 0.5 * dot(&v, &speeds);
        work.damping += step * self.motion.damping * (kinetic + work.kinetic);
        work.kinetic = kinetic;
        let last = self.way.record.last();
        work.elastic = last.elastic_energy;
        work.plastic = last.plastic_work;
        self.g = waiting(&balanced.forces);
        self.outside = outside;
        self.v = v;
        self.a = a;
        self.way.state = balanced.state;
        self.points.push(MotionPoint {
            time,
            history: self.way.record.history.len() - 1,
            step,
            work,
            momentum: self.momentum(),
            watched: self.watched(),
        });
    }

    /// Keeps the fields of the present state with its speeds.
    fn keep(&mut self) {
        let before = self.way.record.kept.len();
        self.way.record.keep(&self.way.state);
        if self.way.record.kept.len() > before {
            let layout = &self.way.ready.layout;
            let bodies = 0..self.way.ready.solids.len();
            let own = |b| self.v[layout.of_body(b)].to_vec();
            self.speeds.push(bodies.map(own).collect());
        }
    }

    fn momentum(&self) -> [f64; 3] {
        let layout = &self.way.ready.layout;
        let own = self.masses.times(&self.v);
        let mut out = [0.0; 3];
        for b in 0..self.way.ready.solids.len() {
            for (i, p) in own[layout.of_body(b)].iter().enumerate() {
                out[i % 3] += p;
            }
        }
        out
    }

    fn watched(&self) -> Vec<[f64; 3]> {
        let ready = self.way.ready;
        let each = ready.study.watched.iter().map(|w| {
            let at = 3 * (ready.layout.first_node[w.body] + w.node as usize);
            [self.v[at], self.v[at + 1], self.v[at + 2]]
        });
        each.collect()
    }
}

/// A balanced step and how things move at its end.
struct Done {
    balanced: Balanced,
    v: Vec<f64>,
    a: Vec<f64>,
    error: f64,
}
