// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free motions in time: the embedded Runge-Kutta pair of orders 5 and 4 of
//! Dormand and Prince ("A family of embedded Runge-Kutta formulae", 1980)
//! with a step that keeps the error small, and after every step the bodies
//! brought back onto their joints (Eich, "Convergence results for a
//! coordinate projection method applied to mechanical systems with algebraic
//! constraints", 1993). Why so: docs/design/motion.md, "Time".

use crate::acceleration::Answer;
use crate::peaks::Peaks;
use crate::project::{positions, speeds, CONTRADICTION};
use crate::run::Counted;
use crate::state::{Place, Speed, State};
use crate::system::System;
use crate::MotionError;
use glam::{DQuat, DVec3};

const C: [f64; 7] = [0.0, 0.2, 0.3, 0.8, 8.0 / 9.0, 1.0, 1.0];
const A: [[f64; 6]; 7] = [
    [0.0; 6],
    [0.2, 0.0, 0.0, 0.0, 0.0, 0.0],
    [3.0 / 40.0, 9.0 / 40.0, 0.0, 0.0, 0.0, 0.0],
    [44.0 / 45.0, -56.0 / 15.0, 32.0 / 9.0, 0.0, 0.0, 0.0],
    [
        19372.0 / 6561.0,
        -25360.0 / 2187.0,
        64448.0 / 6561.0,
        -212.0 / 729.0,
        0.0,
        0.0,
    ],
    [
        9017.0 / 3168.0,
        -355.0 / 33.0,
        46732.0 / 5247.0,
        49.0 / 176.0,
        -5103.0 / 18656.0,
        0.0,
    ],
    // Also the weights of the result.
    [
        35.0 / 384.0,
        0.0,
        500.0 / 1113.0,
        125.0 / 192.0,
        -2187.0 / 6784.0,
        11.0 / 84.0,
    ],
];
/// The result of order 5 less that of order 4.
const E: [f64; 7] = [
    71.0 / 57600.0,
    0.0,
    -71.0 / 16695.0,
    71.0 / 1920.0,
    -17253.0 / 339200.0,
    22.0 / 525.0,
    -1.0 / 40.0,
];

/// Numbers of one body: place, turn, speed, turning.
const OWN: usize = 13;
/// The furthest a body turns in a step, rad: angles are counted from step to
/// step.
const TURN: f64 = 1.0;
/// Steps smaller than this part of the whole time are no steps.
const LEAST: f64 = 1e-13;
/// This part of the whole time further on, a mechanism that only has stiff
/// springs still closes; one that is locked does not.
const AHEAD: f64 = 1e-6;

/// The state as a row of numbers: the bodies, the shapes of those that bend
/// and their speeds, the lengths in the belts, and
/// the energies given and lost.
fn pack(s: &State, sums: [f64; 2]) -> Vec<f64> {
    let mut y = Vec::with_capacity(OWN * s.places.len() + 2);
    for (p, v) in s.places.iter().zip(&s.speeds) {
        y.extend(p.at.to_array());
        y.extend(p.turn.to_array());
        y.extend(v.along.to_array());
        y.extend(v.turning.to_array());
    }
    y.extend(&s.bent);
    y.extend(&s.bending);
    y.extend(&s.ropes);
    y.extend(sums);
    y
}

/// The state `y` stands for, with the turns and meetings of `like`.
fn unpack(sys: &System, y: &[f64], like: &State) -> State {
    let three = |c: &[f64]| DVec3::new(c[0], c[1], c[2]);
    let (mut places, mut speeds) = (Vec::new(), Vec::new());
    for c in y.chunks_exact(OWN).take(like.places.len()) {
        places.push(Place {
            at: three(&c[0..3]),
            turn: DQuat::from_xyzw(c[3], c[4], c[5], c[6]).normalize(),
        });
        speeds.push(Speed {
            along: three(&c[7..10]),
            turning: three(&c[10..13]),
        });
    }
    let (more, shapes) = (&y[OWN * like.places.len()..], like.bent.len());
    let mut out = State {
        places,
        speeds,
        turned: like.turned.clone(),
        met: like.met.clone(),
        ropes: more[2 * shapes..][..like.ropes.len()].to_vec(),
        bent: more[..shapes].to_vec(),
        bending: more[shapes..2 * shapes].to_vec(),
        stiff: like.stiff,
    };
    sys.carry(&mut out);
    out
}

/// How the numbers of `s` change.
fn change(s: &State, a: &Answer) -> Vec<f64> {
    let mut d = Vec::with_capacity(OWN * s.places.len() + 2);
    for ((p, v), a) in s.places.iter().zip(&s.speeds).zip(&a.accelerations) {
        let w = v.turning;
        let q = DQuat::from_xyzw(w.x, w.y, w.z, 0.0) * p.turn;
        d.extend(v.along.to_array());
        d.extend(q.to_array().map(|c| 0.5 * c));
        d.extend(a.along.to_array());
        d.extend(a.turning.to_array());
    }
    d.extend(&s.bending);
    d.extend(&a.bent);
    d.extend(&a.gathered.ropes);
    d.extend([a.gathered.flow.given, a.gathered.flow.lost]);
    d
}

/// `y` moved on by `h` along the sum of `slopes`, each `by` times.
fn moved(y: &[f64], h: f64, by: &[f64], slopes: &[Vec<f64>]) -> Vec<f64> {
    let mut out = y.to_vec();
    for (k, d) in by.iter().zip(slopes).filter(|(k, _)| **k != 0.0) {
        for (o, d) in out.iter_mut().zip(d) {
            *o += h * k * d;
        }
    }
    out
}

/// The free motion of a system.
pub(crate) struct Free {
    /// The error a step may make, as a part.
    pub accuracy: f64,
    /// The whole time, and the last step.
    pub time: f64,
    pub step: f64,
    /// The fastest anything has been.
    pub fastest: f64,
}

impl Free {
    pub fn new(sys: &System, s: &State, accuracy: f64, time: f64) -> Free {
        let falling = (sys.model.gravity.length() * sys.size).sqrt();
        let mut out = Free {
            accuracy,
            time,
            step: 0.0,
            fastest: falling.max(sys.size / time),
        };
        out.look(sys, s);
        out.step = (1e-3 * time).min(0.01 * sys.size / out.fastest);
        out
    }

    fn look(&mut self, sys: &System, s: &State) {
        for v in &s.speeds {
            let rim = v.turning.length() * sys.size;
            self.fastest = self.fastest.max(v.along.length()).max(rim);
        }
    }

    /// The largest error in `off` against what is allowed.
    fn error(&self, sys: &System, off: &[f64], bodies: usize) -> f64 {
        let most = [
            (0..3, sys.size),
            (3..7, 1.0),
            (7..10, self.fastest),
            (10..13, self.fastest / sys.size),
        ];
        let mut out: f64 = 0.0;
        // A shape has a mass of 1: it is measured as the way of the whole body
        // would be.
        let shapes = sys.shapes();
        let root = kangal_field::largest(sys.model.bodies.iter().map(|b| b.mass)).sqrt();
        // The shapes, their speeds, the lengths in the belts; then come the
        // two energies.
        for (i, v) in off[OWN * bodies..off.len() - 2].iter().enumerate() {
            let size = match i {
                i if i < shapes => sys.size * root,
                i if i < 2 * shapes => self.fastest * root,
                _ => sys.size,
            };
            if !v.is_finite() {
                return f64::INFINITY;
            }
            out = out.max(v.abs() / (self.accuracy * size));
        }
        for c in off.chunks_exact(OWN).take(bodies) {
            for (range, size) in &most {
                for v in &c[range.clone()] {
                    if !v.is_finite() {
                        return f64::INFINITY;
                    }
                    out = out.max(v.abs() / (self.accuracy * size));
                }
            }
        }
        out
    }

    /// One attempt from `t` over `h`; the new state with its sums and the
    /// error against what is allowed.
    fn attempt(
        &self,
        sys: &System,
        s: &State,
        a: &Answer,
        (t, h): (f64, f64),
        sums: [f64; 2],
    ) -> (State, [f64; 2], f64) {
        let y = pack(s, sums);
        let mut slopes = vec![change(s, a)];
        let mut last = Vec::new();
        for (by, c) in A.iter().zip(C).skip(1) {
            last = moved(&y, h, by, &slopes);
            let at = unpack(sys, &last, s);
            let answer = sys.answer(&at, t + c * h, &a.forces);
            slopes.push(change(&at, &answer));
        }
        let zero = vec![0.0; y.len()];
        let off = moved(&zero, h, &E, &slopes);
        let n = y.len();
        let error = self.error(sys, &off, s.places.len());
        (unpack(sys, &last, s), [last[n - 2], last[n - 1]], error)
    }

    /// Goes from `from` to `to`.
    pub fn go(
        &mut self,
        sys: &System,
        s: &mut State,
        a: &mut Answer,
        (from, to): (f64, f64),
        sums: &mut [f64; 2],
        (counted, peaks): (&mut Counted, &mut Peaks),
    ) -> Result<(), MotionError> {
        let mut t = from;
        // As in `follow.rs`: drives that repeat nothing cannot contradict,
        // and a contradiction then comes from a step too near to a lock.
        let can_fight = a.held.repeats(sys.lasting);
        while t < to {
            if counted.steps + counted.rejected >= counted.most {
                return Err(self.no_further(sys, s, t));
            }
            let fastest = s.speeds.iter().map(|v| v.turning.length());
            let turning = fastest.fold(0.0, f64::max);
            let mut h = self.step;
            if h * turning > TURN {
                h = TURN / turning;
            }
            let ends = t + 1.000_001 * h >= to;
            if ends {
                h = to - t;
            }
            let (mut next, given, error) = self.attempt(sys, s, a, (t, h), *sums);
            let end = if ends { to } else { t + h };
            let answer = (error <= 1.0 && self.back(sys, &mut next, end))
                .then(|| sys.answer(&next, end, &a.forces));
            let agrees = |a: &Answer| a.contradiction <= CONTRADICTION;
            let by = if error > 0.0 {
                (0.9 * error.powf(-0.2)).clamp(0.2, 5.0)
            } else {
                5.0
            };
            let Some(answer) = answer.filter(|a| can_fight || agrees(a)) else {
                counted.rejected += 1;
                self.step = h * by.min(0.5);
                if self.step < LEAST * self.time {
                    return Err(self.no_further(sys, s, t));
                }
                continue;
            };
            // A step cut short by the end says nothing against the last one.
            self.step = if ends { self.step.max(h * by) } else { h * by };
            if !agrees(&answer) {
                return Err(MotionError::Fighting(end));
            }
            sys.note_meetings(&mut next, &answer.touches);
            self.look(sys, &next);
            peaks.look(sys, &next, &answer, end, given);
            counted.steps += 1;
            counted.jammed |= !answer.settled;
            (*s, *a, *sums) = (next, answer, given);
            t = end;
        }
        Ok(())
    }

    /// Why the motion ends at `t`, where the steps vanish: at a lock the
    /// speeds grow without limit, and the error of a step with them, so the
    /// steps alone do not tell. Its joints and drives cannot hold a little
    /// later.
    fn no_further(&self, sys: &System, s: &State, t: f64) -> MotionError {
        match self.back(sys, &mut s.clone(), t + AHEAD * self.time) {
            true => MotionError::TooStiff(t),
            false => MotionError::Stuck(t),
        }
    }

    /// Brings `s` back onto its joints at `t`; false when it is too far off.
    fn back(&self, sys: &System, s: &mut State, t: f64) -> bool {
        let wanted = |k: usize| -> Vec<f64> {
            let of = sys.equations.iter().map(|e| sys.wanted(e, t)[k]);
            of.collect()
        };
        sys.count_turns(s);
        let closed = positions(sys, s, &sys.equations, &wanted(0));
        closed && {
            speeds(sys, s, &sys.equations, &wanted(1));
            sys.count_turns(s);
            true
        }
    }
}
