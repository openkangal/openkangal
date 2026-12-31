// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a mechanism comes to rest, and how it swings about that place
//! (docs/design/motion.md, "Rest"; A. A. Shabana, Dynamics of Multibody
//! Systems, small motions about an equilibrium).
//!
//! The drives stand where they are at the start. Without speed the
//! acceleration of the free motions is what is out of balance. How it
//! changes along each of them, with the bodies brought back onto their
//! joints, is a stiffness; steps by it, always downhill, lead to a place
//! where nothing pulls. There the same matrix gives the small swings. The
//! free motions are orthonormal by the masses, so its values are squares of
//! circular frequencies.

use crate::linalg::{growth, symmetric};
use crate::model::How;
use crate::project::positions;
use crate::start::placed;
use crate::state::{turned_inertia, Place, Speed, State};
use crate::system::System;
use crate::{Flanks, Friction, Law, Model, MotionError};
use glam::DMat3;

/// A place where nothing moves.
#[derive(Clone, Debug)]
pub struct Rest {
    pub places: Vec<Place>,
    /// The angle of each joint, all turns counted.
    pub(crate) turned: Vec<f64>,
    /// The angle and the way of each joint; 0 for a motion without a value.
    pub values: Vec<[f64; 2]>,
    /// The small motions about it, the slowest first.
    pub motions: Vec<SmallMotion>,
    pub steps: usize,
    /// Some forces have no energy of place, as one that turns with its part.
    /// The small motions then say nothing of whether the place holds: a swing
    /// can take more out of such a force each time.
    pub without_energy: bool,
    /// Then how fast the fastest motion about the place grows, 1/s; 0 when
    /// none does.
    pub grows: f64,
}

/// A small motion about a place of rest.
#[derive(Clone, Debug)]
pub struct SmallMotion {
    /// The square of its circular frequency; below 0 it falls away from the
    /// place, 0: it stays wherever it is put.
    pub square: f64,
    /// Its damping, as a part of the one with which it would not swing any
    /// more; right while it is small.
    pub damping: f64,
    /// How each body moves in it.
    pub shape: Vec<Speed>,
}

impl Rest {
    /// Does it leave the place at the slightest touch?
    pub fn is_unstable(&self) -> bool {
        match self.without_energy {
            true => self.grows > 0.0,
            false => self.motions.iter().any(SmallMotion::falls),
        }
    }
}

impl SmallMotion {
    /// Swings in a second, without damping; `None`: it does not swing.
    pub fn frequency(&self) -> Option<f64> {
        (self.square > 0.0).then(|| self.square.sqrt() / std::f64::consts::TAU)
    }

    pub fn falls(&self) -> bool {
        self.square < 0.0
    }
}

/// A free motion counts as in balance when its pull is this part of all that
/// pulls, or when it is so near to its place (radians, or part of the size).
const SETTLED: f64 = 1e-9;
const STEPS: usize = 400;
/// The furthest a body goes in a step: radians, and part of the size.
const TURN: f64 = 0.3;
const SLIDE: f64 = 0.2;
const HALVINGS: usize = 24;
/// How far each motion is moved to see how the forces change.
const NUDGE: f64 = 1e-5;
/// How fast, 1/s: dampers are straight lines, so any speed will do.
const CREEP: f64 = 1e-3;
/// Stiffnesses below this part of the largest are none.
const FLAT: f64 = 1e-6;
/// More than this part of the stiffness is not the same both ways.
const UNEVEN: f64 = 1e-4;
/// Motions that grow more slowly than this part of the fastest swing do not:
/// what is left of moving each one a little is as large.
const GROWS: f64 = 1e-4;

/// `model` as it stands: drives held at their start, without speeds, dry
/// friction and contact, all of which leave many places of rest.
fn held(model: &Model) -> Model {
    let mut out = model.clone();
    for d in &mut out.drives {
        if let How::Follows(law) = &d.how {
            d.how = How::Follows(Law::still(law.at(0.0)[0]));
        }
    }
    for j in &mut out.joints {
        j.friction = j.friction.map(|f| Friction {
            coefficient: 0.0,
            drag: 0.0,
            ..f
        });
    }
    for b in &mut out.bodies {
        (b.speed, b.turning) = Default::default();
    }
    for s in &mut out.start {
        s.speed = None;
    }
    // What a stop takes from a blow is no damper.
    for s in &mut out.stops {
        s.bounce = 1.0;
    }
    for t in &mut out.teeth {
        if let Flanks::Give { bounce, .. } = &mut t.flanks {
            *bounce = 1.0;
        }
    }
    out.contacts.clear();
    out
}

type Motions = Vec<Vec<Speed>>;

struct Balance<'a, 'm> {
    sys: &'a System<'m>,
    /// What the equations are held at.
    wanted: Vec<f64>,
}

impl Balance<'_, '_> {
    /// Twice the energy `a` and `b` have in common.
    fn common(&self, s: &State, a: &[Speed], b: &[Speed]) -> f64 {
        let bodies = self.sys.model.bodies.iter().enumerate();
        let own = bodies.filter(|(_, b)| !b.fixed).map(|(i, body)| {
            let inertia = turned_inertia(&body.inertia, &s.places[i]);
            body.mass * a[i].along.dot(b[i].along) + a[i].turning.dot(inertia * b[i].turning)
        });
        own.sum()
    }

    /// `motion` without what the joints do not let happen.
    fn let_through(&self, s: &State, motions: &[Vec<Speed>]) -> Motions {
        let held = self.sys.hold(s, &self.sys.equations);
        let of = |m: &Vec<Speed>| {
            let off: Vec<f64> = held.times(m).iter().map(|v| -v).collect();
            let mut out = held.motion(&held.forces(&off)).bodies;
            for (o, m) in out.iter_mut().zip(m) {
                o.along += m.along;
                o.turning += m.turning;
            }
            out
        };
        motions.iter().map(of).collect()
    }

    /// The motions the joints and drives leave, orthonormal by the masses.
    fn free(&self, s: &State) -> Motions {
        let count = s.places.len();
        let inverse = inverses(self.sys, s);
        let mut all = Motions::new();
        for (i, (mass, inertia)) in inverse.iter().enumerate().filter(|(_, m)| m.0 > 0.0) {
            for axis in glam::DVec3::AXES {
                let mut own = [Speed::default(); 2];
                own[0].along = mass.sqrt() * axis;
                own[1].turning = axis.dot(*inertia * axis).sqrt() * axis;
                all.extend(own.map(|o| {
                    let mut out = vec![Speed::default(); count];
                    out[i] = o;
                    out
                }));
            }
        }
        let rank = self.sys.hold(s, &self.sys.equations).rank();
        let free = self.sys.motions() - rank;
        let mut left = self.let_through(s, &all);
        let mut out = Motions::with_capacity(free);
        // The largest that is left is the next one, less what is there.
        while out.len() < free {
            let sizes = left.iter().map(|m| self.common(s, m, m));
            let largest = sizes.enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
            let Some((i, square)) = largest.filter(|l| l.1 > 0.0) else {
                break;
            };
            let next = sum(&[(1.0 / square.sqrt(), &left[i])], count);
            for m in &mut left {
                // Twice, for what rounding leaves.
                for _ in 0..2 {
                    let part = self.common(s, m, &next);
                    *m = sum(&[(1.0, &*m), (-part, &next)], count);
                }
            }
            out.push(next);
        }
        out
    }

    /// What pulls along each of `motions` in state `s`.
    fn pulls(&self, s: &State, motions: &[Vec<Speed>]) -> Vec<f64> {
        let answer = self.sys.answer(s, 0.0, &[]);
        let along = |m: &Vec<Speed>| self.common(s, m, &answer.accelerations);
        motions.iter().map(along).collect()
    }

    /// All that pulls, whatever it cancels out against, in the size of
    /// [`Balance::pulls`].
    fn pulling(&self, s: &State) -> f64 {
        let inverse = inverses(self.sys, s);
        let gravity = self.sys.model.gravity.length();
        let moving = self.sys.model.bodies.iter().filter(|b| !b.fixed);
        let weight: f64 = moving.map(|b| b.mass.sqrt() * gravity).sum();
        let answer = self.sys.answer(s, 0.0, &[]);
        let of = |a: &crate::Applied| {
            let (mass, inertia) = inverse[a.body];
            let moment = a.moment + (a.at - s.places[a.body].at).cross(a.force);
            mass.sqrt() * a.force.length() + moment.dot(inertia * moment).max(0.0).sqrt()
        };
        weight + answer.gathered.applied.iter().map(of).sum::<f64>()
    }

    /// `s` moved by `by` times `motion` and brought back onto its joints;
    /// `None`: they cannot hold there.
    fn moved(&self, s: &State, motion: &[Speed], by: f64) -> Option<State> {
        let mut out = s.clone();
        for (p, m) in out.places.iter_mut().zip(motion) {
            if *m != Speed::default() {
                *p = p.moved(by * m.along, by * m.turning);
            }
        }
        self.sys.count_turns(&mut out);
        let closed = positions(self.sys, &mut out, &self.sys.equations, &self.wanted);
        self.sys.count_turns(&mut out);
        closed.then_some(out)
    }

    /// The largest turn of `motion`, or way as a part of the size.
    fn reach(&self, motion: &[Speed]) -> [f64; 2] {
        let turn = motion.iter().map(|m| m.turning.length());
        let way = motion.iter().map(|m| m.along.length() / self.sys.size);
        [
            turn.fold(0.0, kangal_field::larger),
            way.fold(0.0, kangal_field::larger),
        ]
    }

    /// How the pull along each of `free` falls when the mechanism is moved
    /// along each other one, by rows.
    fn stiffness(&self, s: &State, free: &Motions) -> Result<Vec<f64>, MotionError> {
        let n = free.len();
        let mut out = vec![0.0; n * n];
        for (l, motion) in free.iter().enumerate() {
            let [turn, way] = self.reach(motion);
            let h = NUDGE / turn.max(way);
            let side = |by: f64| -> Result<Vec<f64>, MotionError> {
                let next = self.moved(s, motion, by).ok_or(MotionError::NoRest)?;
                let own = self.let_through(&next, free);
                Ok(self.pulls(&next, &own))
            };
            let (fore, back) = (side(h)?, side(-h)?);
            for k in 0..n {
                out[k * n + l] = (back[k] - fore[k]) / (2.0 * h);
            }
        }
        Ok(out)
    }

    /// The same for the speeds: what the dampers hold against.
    fn damping(&self, s: &State, free: &Motions) -> Vec<f64> {
        let n = free.len();
        let mut out = vec![0.0; n * n];
        for (l, motion) in free.iter().enumerate() {
            let [turn, way] = self.reach(motion);
            let h = CREEP / turn.max(way);
            let side = |by: f64| {
                let mut next = s.clone();
                next.speeds = sum(&[(by, motion)], s.speeds.len());
                self.pulls(&next, free)
            };
            let (fore, back) = (side(h), side(-h));
            for k in 0..n {
                out[k * n + l] = (back[k] - fore[k]) / (2.0 * h);
            }
        }
        out
    }
}

/// The inverse of the mass and of the inertia of each body where it is.
fn inverses(sys: &System, s: &State) -> Vec<(f64, DMat3)> {
    let turned = |((m, i), p): (&(f64, DMat3), &Place)| (*m, turned_inertia(i, p));
    sys.inverse.iter().zip(&s.places).map(turned).collect()
}

/// The sum of `all`, each so many times.
fn sum(all: &[(f64, &Vec<Speed>)], count: usize) -> Vec<Speed> {
    let mut out = vec![Speed::default(); count];
    for (by, motion) in all {
        for (o, m) in out.iter_mut().zip(*motion) {
            o.along += *by * m.along;
            o.turning += *by * m.turning;
        }
    }
    out
}

/// `a` made the same both ways, and whether it was far from that.
fn evened(a: &[f64], n: usize) -> (Vec<f64>, bool) {
    let largest = kangal_field::largest(a.iter().map(|v| v.abs()));
    let other = |k: usize| a[(k % n) * n + k / n];
    let off = (0..a.len()).map(|k| (a[k] - other(k)).abs());
    let uneven = off.fold(0.0, kangal_field::larger) > UNEVEN * largest;
    let even = (0..a.len()).map(|k| 0.5 * (a[k] + other(k))).collect();
    (even, uneven)
}

/// Looks for the place of rest that is reached going downhill from where
/// `model` starts. Dry friction and contacts are left out. `go_on`: false
/// stops it.
pub(crate) fn rest(model: &Model, go_on: &mut dyn FnMut() -> bool) -> Result<Rest, MotionError> {
    let model = held(model);
    let sys = System::new(&model)?;
    let mut s = placed(&sys)?;
    let wanted = sys.equations.iter().map(|e| sys.wanted(e, 0.0)[0]);
    let own = Balance {
        sys: &sys,
        wanted: wanted.collect(),
    };
    let count = s.places.len();
    for steps in 0..STEPS {
        if !go_on() {
            return Err(MotionError::Stopped);
        }
        let free = own.free(&s);
        let n = free.len();
        let stiffness = own.stiffness(&s, &free)?;
        let (even, without_energy) = evened(&stiffness, n);
        let (values, vectors) = symmetric(even, n);
        // The motions in which no other one has a part.
        let clear: Motions = (0..n)
            .map(|i| {
                let parts: Vec<_> = (0..n).map(|k| (vectors[k * n + i], &free[k])).collect();
                sum(&parts, count)
            })
            .collect();
        let pulls = own.pulls(&s, &clear);
        let all = own.pulling(&s);
        if !pulls.iter().all(|p| p.is_finite()) {
            return Err(MotionError::NoRest);
        }
        let ways: Vec<f64> = (0..n)
            .map(|i| {
                let [turn, way] = own.reach(&clear[i]);
                let far = pulls[i] / values[i].abs();
                let near = far.abs() * turn.max(way) <= SETTLED;
                if pulls[i].abs() <= SETTLED * all || near {
                    0.0
                } else {
                    // Along a motion without stiffness as far as a step goes.
                    let most = 1.0 / turn.max(way);
                    far.clamp(-most, most)
                }
            })
            .collect();
        if ways.iter().all(|w| *w == 0.0) {
            let grows = match without_energy {
                true => growing(&stiffness, &own.damping(&s, &free), n),
                false => 0.0,
            };
            return Ok(Rest {
                grows,
                values: values_at(&sys, &s),
                motions: small(&own, &s, clear, &values),
                places: s.places,
                turned: s.turned,
                steps,
                without_energy,
            });
        }
        let parts: Vec<_> = ways.iter().copied().zip(&clear).collect();
        let step = sum(&parts, count);
        let [turn, way] = own.reach(&step);
        let mut by = 1f64.min(TURN / turn).min(SLIDE / way);
        let work = |pulls: &[f64]| -> f64 { pulls.iter().zip(&ways).map(|(p, w)| p * w).sum() };
        let first = work(&pulls);
        let mut next = None;
        for _ in 0..HALVINGS {
            let there = own.moved(&s, &step, by);
            // Pulled back as hard as it was pulled there it has gone too far.
            let fits = there.filter(|n| {
                let clear = own.let_through(n, &clear);
                work(&own.pulls(n, &clear)) >= -0.5 * first
            });
            if fits.is_some() {
                next = fits;
                break;
            }
            by *= 0.5;
        }
        s = next.ok_or(MotionError::NoRest)?;
    }
    Err(MotionError::NoRest)
}

/// How fast the motions with this stiffness and damping, not the same both
/// ways, leave the place; 0: they do not.
fn growing(stiffness: &[f64], damping: &[f64], n: usize) -> f64 {
    let fastest = kangal_field::largest(stiffness.iter().map(|v| v.abs())).sqrt();
    let rate = growth(stiffness, damping, n);
    match rate > GROWS * fastest {
        true => rate,
        false => 0.0,
    }
}

fn values_at(sys: &System, s: &State) -> Vec<[f64; 2]> {
    let joints = sys.model.joints.iter().enumerate();
    let of = |(j, joint): (usize, &crate::Joint)| {
        [crate::Along::Turn, crate::Along::Slide].map(|along| match joint.has(along) {
            true => sys.now(s, j, along)[0],
            false => 0.0,
        })
    };
    joints.map(of).collect()
}

/// The small motions `clear` with the squares `values`.
fn small(own: &Balance, s: &State, clear: Motions, values: &[f64]) -> Vec<SmallMotion> {
    let n = clear.len();
    let damping = own.damping(s, &clear);
    let falling = own.sys.model.gravity.length() / own.sys.size;
    let largest = values.iter().map(|v| v.abs()).fold(falling, f64::max);
    let mut out: Vec<SmallMotion> = (clear.into_iter().zip(values).enumerate())
        .map(|(i, (shape, value))| {
            let square = if value.abs() <= FLAT * largest {
                0.0
            } else {
                *value
            };
            let damping = match square > 0.0 {
                true => 0.5 * damping[i * n + i] / square.sqrt(),
                false => 0.0,
            };
            SmallMotion {
                square,
                damping,
                shape,
            }
        })
        .collect();
    out.sort_by(|a, b| a.square.total_cmp(&b.square));
    out
}
