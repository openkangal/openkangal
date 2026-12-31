// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joint coordinates between rigid bodies (docs/design/kinematics.md): the
//! angle a body has turned about an axis, or the length it has moved along
//! one, relative to another body. A [`Linked`] relation holds a sum of them
//! at a value: one coordinate alone is a command (a driven joint) or a stop,
//! two are a gear.
//!
//! An angle alone does not say how many turns were made. Each coordinate
//! carries the value it had last (`near`) and is read within half a turn of
//! it, so a caller that moves in steps and calls [`Rigid::remember`] after
//! each keeps count of the turns.

use crate::rigid::{add, cross, dot, norm, scale, sub, unit, At, Body, Pose, Rigid, V3};
use crate::rigid::{Relation, RigidOptions, RigidReport};
use crate::track::Curved;
use std::f64::consts::{PI, TAU};

/// What a coordinate measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    /// The angle of the second body about the axis, radians, right-handed.
    Turn,
    /// The distance of the second body along the axis.
    Slide,
}

/// The place of body `b` relative to body `a` about or along an axis of `a`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coordinate {
    pub along: Along,
    /// A point of the axis, in the first body.
    pub a: At,
    /// The direction of the axis, in the first body.
    pub axis: V3,
    /// The point of the second body that is at `a` where the slide is 0.
    pub b: At,
    /// Two directions across the axis, in the first and the second body:
    /// the angle is 0 where they agree.
    pub zero: (V3, V3),
    /// The angle it had last: the turns are counted from there.
    pub near: f64,
}

impl Coordinate {
    /// Its value at `poses`: radians (all turns counted) or a length.
    pub fn value(&self, poses: &[Pose]) -> f64 {
        let (pa, pb) = (&poses[self.a.0], &poses[self.b.0]);
        let k = unit(pa.direction(self.axis));
        match self.along {
            Along::Slide => dot(k, sub(pb.point(self.b.1), pa.point(self.a.1))),
            Along::Turn => {
                let (ua, ub) = (pa.direction(self.zero.0), pb.direction(self.zero.1));
                let angle = dot(k, cross(ua, ub)).atan2(dot(ua, ub));
                angle + TAU * ((self.near - angle) / TAU).round()
            }
        }
    }

    /// How fast its value changes while the bodies move at `rates`.
    pub fn rate(&self, poses: &[Pose], rates: &[crate::rigid_rates::Rate]) -> f64 {
        self.gradient(poses)
            .iter()
            .map(|(body, t, w)| dot(*t, rates[*body].origin) + dot(*w, rates[*body].turn))
            .sum()
    }

    /// The change of its value with a small motion of a body: for each of
    /// the two bodies, with its translation and with its turn about its own
    /// origin.
    fn gradient(&self, poses: &[Pose]) -> [(usize, V3, V3); 2] {
        let (pa, pb) = (&poses[self.a.0], &poses[self.b.0]);
        let k = unit(pa.direction(self.axis));
        match self.along {
            Along::Turn => [
                (self.a.0, [0.0; 3], scale(k, -1.0)),
                (self.b.0, [0.0; 3], k),
            ],
            Along::Slide => {
                let ra = pa.direction(self.a.1);
                let rb = pb.direction(self.b.1);
                let d = sub(pb.point(self.b.1), pa.point(self.a.1));
                [
                    (self.a.0, scale(k, -1.0), sub(cross(k, d), cross(ra, k))),
                    (self.b.0, k, cross(rb, k)),
                ]
            }
        }
    }
}

/// `first + ratio * second = value`: a coordinate held or driven, or two
/// coordinates that move together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Linked {
    pub first: Coordinate,
    /// The second coordinate with its ratio.
    pub second: Option<(Coordinate, f64)>,
    pub value: f64,
}

impl Linked {
    /// A coordinate held at `value`.
    pub fn held(c: Coordinate, value: f64) -> Linked {
        Linked {
            first: c,
            second: None,
            value,
        }
    }

    pub(crate) fn residual(&self, poses: &[Pose]) -> f64 {
        let more = self.second.map_or(0.0, |(c, k)| k * c.value(poses));
        self.first.value(poses) + more - self.value
    }

    pub(crate) fn gradient(&self, poses: &[Pose], out: &mut Vec<(usize, V3, V3)>) {
        out.extend(self.first.gradient(poses));
        if let Some((c, k)) = self.second {
            out.extend(
                c.gradient(poses)
                    .map(|(body, t, w)| (body, scale(t, k), scale(w, k))),
            );
        }
    }
}

impl Relation {
    /// The two bodies it relates (of a [`Linked`] one those of its first
    /// coordinate). `None`: one on a curve, whose curves have its bodies.
    pub fn bodies(&self) -> Option<[usize; 2]> {
        Some(match *self {
            Relation::PointPoint { a, b } => [a.0, b.0],
            Relation::PointLine { a, b }
            | Relation::PointPlane { a, b, .. }
            | Relation::LineDistance { a, b, .. } => [a.0, b.0],
            Relation::Parallel { a, b, .. }
            | Relation::Cosine { a, b, .. }
            | Relation::Turned { a, b, .. } => [a.0, b.0],
            Relation::Untwisted { a, b } => [a.0, b.0],
            Relation::Linked(l) => [l.first.a.0, l.first.b.0],
            Relation::Curved(_) => return None,
        })
    }

    /// The same relation between the bodies `to` gives for its own. One on a
    /// curve stays as it is: its curves have its bodies.
    pub fn between(mut self, to: impl Fn(usize) -> usize) -> Relation {
        match &mut self {
            Relation::PointPoint { a, b } => (a.0, b.0) = (to(a.0), to(b.0)),
            Relation::PointLine { a, b }
            | Relation::PointPlane { a, b, .. }
            | Relation::LineDistance { a, b, .. } => {
                (a.0, b.0) = (to(a.0), to(b.0));
            }
            Relation::Parallel { a, b, .. }
            | Relation::Cosine { a, b, .. }
            | Relation::Turned { a, b, .. } => (a.0, b.0) = (to(a.0), to(b.0)),
            Relation::Untwisted { a, b } => (a.0, b.0) = (to(a.0), to(b.0)),
            Relation::Linked(l) => {
                let coordinates = [Some(&mut l.first), l.second.as_mut().map(|(c, _)| c)];
                for c in coordinates.into_iter().flatten() {
                    (c.a.0, c.b.0) = (to(c.a.0), to(c.b.0));
                }
            }
            Relation::Curved(_) => {}
        }
        self
    }

    /// The value it is held or driven at.
    fn held_at(&self) -> f64 {
        match self {
            Relation::Linked(l) => l.value,
            Relation::Curved(Curved::At(_, s)) => *s,
            _ => 0.0,
        }
    }

    fn hold_at(&mut self, value: f64) {
        match self {
            Relation::Linked(l) => l.value = value,
            Relation::Curved(Curved::At(_, s)) => *s = value,
            _ => {}
        }
    }
}

/// How often a step of [`Rigid::follow`] may be halved.
const HALVINGS: u32 = 7;
/// Where the bodies were one step ago, and the values [`Rigid::follow`]
/// drove then: the motion that carries a linkage on.
#[derive(Clone, Debug, PartialEq)]
pub struct Trail {
    poses: Vec<Pose>,
    values: Vec<(usize, f64)>,
}

impl Trail {
    /// How many times the motion since the trail the one from values `now`
    /// to `next` is (less than 0 for a way back); `None` when others moved.
    fn times(&self, now: &[(usize, f64)], next: &[(usize, f64)]) -> Option<f64> {
        let (mut along, mut length) = (0.0, 0.0);
        if self.values.len() != now.len() {
            return None;
        }
        for ((old, now), next) in self.values.iter().zip(now).zip(next) {
            if old.0 != now.0 {
                return None;
            }
            along += (next.1 - now.1) * (now.1 - old.1);
            length += (now.1 - old.1).powi(2);
        }
        // Not from a hair's step: its direction says nothing.
        (length > 0.0)
            .then(|| along / length)
            .filter(|t| t.abs() < 1e3)
    }
}

/// The furthest a body may turn in one step, radians: more is a jump to
/// another way of closing the linkage.
const JUMP: f64 = 0.7;

/// Where a [`Rigid::follow`] ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Followed {
    /// The part of the way made (1: all of it).
    pub reached: f64,
}

impl Rigid {
    /// The value of each linked coordinate becomes the one its turns are
    /// counted from.
    pub fn remember(&mut self) {
        let poses: Vec<Pose> = self.bodies.iter().map(|b| b.pose).collect();
        for (r, _) in &mut self.relations {
            if let Relation::Linked(l) = r {
                l.first.near = l.first.value(&poses);
                if let Some((c, _)) = &mut l.second {
                    c.near = c.value(&poses);
                }
            }
        }
        self.remember_curves(&poses);
    }

    /// The degrees of freedom of the bodies together: the independent
    /// motions the relations leave.
    pub fn freedom(&self, options: &RigidOptions) -> usize {
        let (rank, unknowns) = self.rank(options);
        unknowns - rank
    }

    /// Solves from where the bodies are without first turning any onto its
    /// target: a step of a motion, whose start is near its end. The bodies
    /// go back when the relations cannot hold.
    pub fn step(&mut self, options: &RigidOptions) -> RigidReport {
        let start: Vec<Body> = self.bodies.clone();
        let (iterations, residual) = self.iterate(options, true);
        let report = RigidReport {
            status: crate::Status::Under,
            converged: residual <= options.tolerance * 10.0,
            iterations,
            residual,
            dof: Vec::new(),
            redundant: Vec::new(),
            conflicting: Vec::new(),
        };
        if !report.converged {
            self.bodies = start;
        }
        report
    }

    /// Takes the value of each relation `targets` (an index into
    /// `relations`, a [`Linked`] one or a place on a curve) to the value given, in steps small
    /// enough that the bodies pass through the positions between: a linkage
    /// keeps the way it is closed. `last` is the motion of the step before,
    /// which carries a linkage through a position where it could go two
    /// ways (a parallelogram with its cranks in line). Ends early where the
    /// mechanism can go no further, with the bodies there.
    pub fn follow(
        &mut self,
        targets: &[(usize, f64)],
        most: f64,
        last: &mut Option<Trail>,
        options: &RigidOptions,
    ) -> Followed {
        let start: Vec<f64> = targets
            .iter()
            .map(|&(i, _)| self.relations[i].0.held_at())
            .collect();
        let (mut done, mut step) = (0.0f64, most.clamp(1e-6, 1.0));
        let least = step / f64::from(1u32 << HALVINGS);
        while done < 1.0 {
            // The last step may end just past a whole number of steps.
            let to = if done + step > 1.0 - 1e-9 {
                1.0
            } else {
                done + step
            };
            let from: Vec<Body> = self.bodies.clone();
            let values = |at: f64| -> Vec<(usize, f64)> {
                targets
                    .iter()
                    .zip(&start)
                    .map(|(&(i, end), &s)| (i, s + (end - s) * at))
                    .collect()
            };
            let (now, next) = (values(done), values(to));
            for &(i, v) in &next {
                self.relations[i].0.hold_at(v);
            }
            let trail = last.as_ref();
            if let Some((t, by)) = trail.and_then(|t| Some((t, t.times(&now, &next)?))) {
                self.carry_on(&t.poses, by);
            }
            let mut ok = self.step(options).converged && !jumped(&from, &self.bodies);
            if !ok {
                // Without the motion of the step before.
                self.bodies.clone_from(&from);
                ok = self.step(options).converged && !jumped(&from, &self.bodies);
            }
            if ok {
                self.remember();
                *last = Some(Trail {
                    poses: from.iter().map(|b| b.pose).collect(),
                    values: now,
                });
                done = to;
                step = (step * 2.0).min(most.clamp(1e-6, 1.0));
                continue;
            }
            self.bodies = from;
            if step <= least {
                break;
            }
            step *= 0.5;
        }
        for (&(i, end), &s) in targets.iter().zip(&start) {
            self.relations[i].0.hold_at(s + (end - s) * done);
        }
        Followed { reached: done }
    }

    /// Moves each free body on by the motion that took it from `prior` to
    /// where it is, times `by`.
    fn carry_on(&mut self, prior: &[Pose], by: f64) {
        for (b, p) in self.bodies.iter_mut().zip(prior) {
            if b.fixed {
                continue;
            }
            let w = scale(b.pose.turned_from(p), by);
            let t = scale(sub(b.pose.t, p.t), by);
            b.pose = Pose {
                rot: crate::rigid::matmul(&crate::rigid::rotation(w), &b.pose.rot),
                t: add(b.pose.t, t),
            };
        }
    }
}

/// Whether a body turned further than a step of a motion does.
fn jumped(from: &[Body], to: &[Body]) -> bool {
    from.iter()
        .zip(to)
        .any(|(a, b)| norm(b.pose.turned_from(&a.pose)) > JUMP)
}

impl Pose {
    /// The rotation vector that takes the orientation of `from` to this one.
    pub fn turned_from(&self, from: &Pose) -> V3 {
        let (a, b) = (&self.rot, &from.rot);
        // self.rot = R * from.rot, so R = self.rot * from.rot transposed.
        let r: [[f64; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| dot(a[i], b[j])));
        let v = [r[2][1] - r[1][2], r[0][2] - r[2][0], r[1][0] - r[0][1]];
        let (s, c) = (norm(v) / 2.0, (r[0][0] + r[1][1] + r[2][2] - 1.0) / 2.0);
        let angle = s.atan2(c);
        if s > 1e-9 {
            return scale(v, angle / (2.0 * s));
        }
        if c > 0.0 {
            return scale(v, 0.5);
        }
        // Half a turn: the axis is in the symmetric part, R = 2 k k' - I.
        let i = (0..3).fold(0, |m, i| if r[i][i] > r[m][m] { i } else { m });
        let mut k = [r[i][0], r[i][1], r[i][2]];
        k[i] += 1.0;
        scale(unit(k), PI)
    }
}

#[cfg(test)]
#[path = "joint_even_tests.rs"]
mod even_tests;
