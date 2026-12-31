// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bolts, springs and joints between points with large displacements: a
//! joint holds on to the nodes of its faces and turns with them. What counts
//! is the motion of its second end against the first in axes that go along
//! with the first; the forces are the slope of an energy of that motion, so
//! they balance wherever the bodies went. Design: `docs/design/nonlinear.md`,
//! "Joints that turn".
//!
//! `grip.rs`: the nodes of an end as one. `spin.rs`: turnings. `following.rs`:
//! loads that turn along with their face.

mod following;
mod grip;
mod spin;

#[cfg(test)]
mod tests;

use super::tensor::{product, transposed, M3, UNIT};
use super::{NonlinearError, Study};
use crate::coupling::vec3::{add_scaled, cross, dot, norm, sub, V3};
use crate::coupling::{Layout, LinkKind, Model, PointJoint, Six};
pub use following::TurningForce;
pub(super) use following::{made_right, Column, Following};
use grip::{Grip, Stand};
use kangal_field::Mesh;
use spin::{about, logarithm, slope, times};

/// A motion that is held is a spring so many times as stiff as the body beside
/// it: it gives way by a small part of what the faces are strained. Much
/// firmer ones would only take more steps where bodies turn far.
const FIRM: f64 = 300.0;
/// The steps with which the slopes of the motion are compared, in radians and
/// as a part of the size of an end.
const NUDGE: f64 = 1e-5;
/// A joint is driven by less than half a turn, in radians.
const MOST_TURN: f64 = 3.0;

/// Which way its axes go.
enum Axes {
    /// With the first end.
    First([V3; 3]),
    /// Nowhere: the second end is the ground, and what it holds or drives is
    /// a direction of the space.
    Ground([V3; 3]),
    /// Along the line between both ends, which are this far apart at first.
    Line(f64),
}

/// The ends of a joint and how they move against each other.
pub(super) struct Turning {
    from: Grip,
    /// `None`: the ground.
    to: Option<Grip>,
    /// The place on each end, on the undeformed bodies.
    at: [V3; 2],
    axes: Axes,
    /// Young's modulus of the softer body beside it.
    young: f64,
}

/// Where both ends are.
struct Now {
    from: Stand,
    to: Option<Stand>,
}

/// The six motions, and for each how it changes with the first end moving and
/// turning, then the second.
type Slopes = [[f64; 12]; 6];

/// What a joint makes of its motion: the force and the stiffness.
pub(super) type Answer = (Six, [Six; 6]);

/// Refuses what turns with no body.
pub(super) fn check(study: &Study) -> Result<(), NonlinearError> {
    let model = study.model;
    let not_yet = |what| Err(NonlinearError::NotYet(what));
    if model.links.iter().any(|l| l.kind == LinkKind::Rigid) {
        return not_yet("rigid links together with large displacements");
    }
    if model
        .points
        .iter()
        .any(|p| p.held.iter().any(Option::is_some))
    {
        return not_yet("points that are held together with large displacements");
    }
    let turned = |s: &super::LoadSet| s.points.iter().any(|p| p[3..].iter().any(|m| *m != 0.0));
    if study.loads.iter().any(turned) {
        return not_yet("moments on points together with large displacements");
    }
    let held = || model.joints.iter().flat_map(|j| j.held.iter().enumerate());
    if held().any(|(k, by)| k >= 3 && by.is_some_and(|v| v.abs() > MOST_TURN)) {
        return not_yet("a joint that is driven by half a turn or more");
    }
    let follows = study.stages.iter().any(|s| s.follow.is_some());
    if follows && study.loads.iter().any(|s| !s.turning.is_empty()) {
        return not_yet("a way beyond the largest load with forces that turn along");
    }
    if follows && held().any(|(_, by)| by.is_some_and(|v| v != 0.0)) {
        return not_yet("a way beyond the largest load with joints that are driven");
    }
    Ok(())
}

/// Makes the turning joints of a model that was assembled.
pub(super) struct Maker<'a> {
    pub model: &'a Model,
    pub layout: &'a Layout,
    pub meshes: &'a [Mesh],
    pub laws: &'a [super::Law],
}

impl Maker<'_> {
    /// Between two points, or a point and the ground.
    fn between(
        &self,
        ends: [Option<usize>; 2],
        at: [V3; 2],
        axes: Axes,
    ) -> Result<Turning, NonlinearError> {
        let bad = || NonlinearError::Input("the end of a joint holds on to no face");
        let grip = |point: usize| -> Result<(Grip, f64), NonlinearError> {
            let link = self.model.links.iter().position(|l| l.point == point);
            let link = link.ok_or_else(bad)?;
            let nodes = self.model.linked_nodes(link, self.layout, self.meshes)?;
            let law = self.laws.get(self.model.links[link].face.body);
            let young = 3.0 * law.ok_or_else(bad)?.shear();
            Ok((Grip::new(&nodes).ok_or_else(bad)?, young))
        };
        let (from, first) = grip(ends[0].ok_or_else(bad)?)?;
        let to = ends[1].map(grip).transpose()?;
        let young = to.as_ref().map_or(first, |t| t.1.min(first));
        Ok(Turning {
            from,
            to: to.map(|t| t.0),
            at,
            axes,
            young,
        })
    }

    /// A bolt, seen from its middle.
    pub fn bolt(&self, ends: [usize; 2], axes: [V3; 3]) -> Result<Turning, NonlinearError> {
        let [a, b] = ends.map(|i| self.model.points[i].place);
        let middle = add_scaled(a, 0.5, sub(b, a));
        self.between(ends.map(Some), [middle; 2], Axes::First(axes))
    }

    pub fn spring(&self, from: usize, to: Option<usize>) -> Result<Turning, NonlinearError> {
        let at = self.model.points[from].place;
        self.between([Some(from), to], [at; 2], Axes::First(UNIT))
    }

    /// A joint that does nothing but pull along the line between its two
    /// points goes on doing so, wherever that line goes.
    pub fn joint(&self, joint: &PointJoint) -> Result<Turning, NonlinearError> {
        let ends = [Some(joint.from), joint.to];
        if let Some(line) = self.line(joint) {
            let at = [joint.from, joint.to.unwrap_or(joint.from)];
            let at = at.map(|p| self.model.points[p].place);
            return self.between(ends, at, Axes::Line(line));
        }
        let axes = match joint.to {
            Some(_) => Axes::First(joint.axes),
            None => Axes::Ground(joint.axes),
        };
        self.between(ends, [joint.at; 2], axes)
    }

    /// How far its points are apart when it only acts along their line.
    fn line(&self, joint: &PointJoint) -> Option<f64> {
        let apart = sub(
            self.model.points[joint.to?].place,
            self.model.points[joint.from].place,
        );
        let length = norm(apart);
        let others = joint.stiffness.iter().flatten().skip(1);
        let alone = others.chain(&joint.at_rest[1..]).all(|v| *v == 0.0)
            && joint.held.iter().all(Option::is_none);
        let along = dot(apart, joint.axes[0]) > (1.0 - 1e-9) * length;
        (length > 0.0 && alone && along).then_some(length)
    }
}

impl Turning {
    /// The freedoms of the nodes of both ends.
    pub fn freedoms(&self) -> Vec<u32> {
        let more = self.to.iter().flat_map(Grip::freedoms);
        self.from.freedoms().chain(more).collect()
    }

    /// The stiffness of a motion that is held, along the axes and about them.
    pub fn firm(&self) -> [f64; 2] {
        let size = self
            .to
            .iter()
            .map(Grip::size)
            .fold(self.from.size(), f64::min);
        let along = FIRM * self.young * size;
        [along, along * size * size]
    }

    fn now(&self, u: &[f64]) -> Now {
        Now {
            from: self.from.stand(u),
            to: self.to.as_ref().map(|g| g.stand(u)),
        }
    }

    /// The six motions and their slopes with the first end moved to `a` and
    /// the second to `b`: middle and turning of each.
    fn look(&self, a: (V3, &M3), b: (V3, &M3)) -> (Six, Slopes) {
        let arm = |at: V3, centre: V3, turn: &M3| times(turn, sub(at, centre));
        let first = arm(self.at[0], self.from.centre, a.1);
        let (second, there) = match &self.to {
            Some(to) => {
                let second = arm(self.at[1], to.centre, b.1);
                (second, add_scaled(b.0, 1.0, second))
            }
            None => ([0.0; 3], self.at[1]),
        };
        let apart = sub(there, add_scaled(a.0, 1.0, first));
        let (mut motion, mut slopes) = ([0.0; 6], [[0.0; 12]; 6]);
        // The motion along `n`, which itself turns with the first end when
        // `turns`.
        let mut along = |k: usize, n: V3, value: f64, turns: bool| {
            motion[k] = value;
            let own = if turns { cross(n, apart) } else { [0.0; 3] };
            let (one, two) = (cross(first, n), cross(second, n));
            for i in 0..3 {
                slopes[k][i] = -n[i];
                slopes[k][3 + i] = own[i] - one[i];
                slopes[k][6 + i] = n[i];
                slopes[k][9 + i] = two[i];
            }
        };
        let (axes, goes) = match &self.axes {
            Axes::Line(was) => {
                let length = norm(apart);
                let line = apart.map(|x| x / length.max(f64::MIN_POSITIVE));
                along(0, line, length - was, false);
                return (motion, slopes);
            }
            Axes::First(axes) => (axes, true),
            Axes::Ground(axes) => (axes, false),
        };
        for (k, axis) in axes.iter().enumerate() {
            let n = if goes { times(a.1, *axis) } else { *axis };
            along(k, n, dot(n, apart), goes);
        }
        // The vector of a turning is the same seen from either side of it.
        let turned = logarithm(&product(&transposed(a.1), b.1));
        let back = transposed(&slope(turned));
        for (k, axis) in axes.iter().enumerate() {
            motion[3 + k] = dot(*axis, turned);
            let own = times(a.1, times(&back, *axis));
            for i in 0..3 {
                slopes[3 + k][3 + i] = -own[i];
                slopes[3 + k][9 + i] = own[i];
            }
        }
        (motion, slopes)
    }

    fn seen(&self, now: &Now) -> (Six, Slopes) {
        let ground = ([0.0; 3], &UNIT);
        let to = now.to.as_ref().map_or(ground, |b| (b.centre, &b.turn));
        self.look((now.from.centre, &now.from.turn), to)
    }

    /// The motion of the second end against the first: along the axes, then
    /// about them.
    pub fn motion(&self, u: &[f64]) -> Six {
        self.seen(&self.now(u)).0
    }

    /// Adds the forces on the nodes to `out` and hands their change to `add`;
    /// `stressed`: with the part of it that comes from the forces themselves.
    pub fn push(
        &self,
        u: &[f64],
        law: impl FnOnce(&Six) -> Answer,
        stressed: bool,
        out: &mut [f64],
        add: &mut dyn FnMut(&[u32], &[f64]),
    ) {
        let now = self.now(u);
        let (motion, slopes) = self.seen(&now);
        let (force, stiffness) = law(&motion);
        let on = gathered(&slopes, &force);
        let part = |i: usize| [-on[i], -on[i + 1], -on[i + 2]];
        self.from.take(&now.from, [part(0), part(3)], out);
        if let (Some(to), Some(at)) = (&self.to, &now.to) {
            to.take(at, [part(6), part(9)], out);
        }
        let mut whole = [[0.0; 12]; 12];
        for (a, row) in slopes.iter().zip(&stiffness) {
            for (b, k) in slopes.iter().zip(row).filter(|x| *x.1 != 0.0) {
                for (to, a) in whole.iter_mut().zip(a) {
                    to.iter_mut().zip(b).for_each(|(o, b)| *o += a * k * b);
                }
            }
        }
        if stressed {
            self.add_turned(&now, &force, &mut whole);
        }
        let freedoms = self.freedoms();
        let block = self.on_nodes(&now, &whole, stressed.then_some(&on));
        add(&freedoms, &block);
    }

    /// How the forces on the two ends change with their motion while the
    /// joint pulls with `force`.
    fn add_turned(&self, now: &Now, force: &Six, whole: &mut [[f64; 12]; 12]) {
        let size = self.from.size();
        let ends = if now.to.is_some() { 12 } else { 6 };
        let still = Ends::of(now);
        for j in 0..ends {
            let by = if j % 6 < 3 { NUDGE * size } else { NUDGE };
            let [more, less] = [by, -by].map(|by| {
                let at = still.nudged(j, by);
                let seen = self.look((at.0[0], &at.1[0]), (at.0[1], &at.1[1]));
                gathered(&seen.1, force)
            });
            for (row, (a, b)) in whole.iter_mut().zip(more.iter().zip(&less)).take(ends) {
                row[j] += (a - b) / (2.0 * by);
            }
        }
    }

    /// The stiffness `whole` between the two ends as one between their nodes.
    /// `on`: what pulls against the ends, whose moments turn with the nodes.
    fn on_nodes(&self, now: &Now, whole: &[[f64; 12]; 12], on: Option<&[f64; 12]>) -> Vec<f64> {
        let ends = [
            (&self.from, Some(&now.from)),
            (self.to.as_ref().unwrap_or(&self.from), now.to.as_ref()),
        ];
        let mut slopes: Vec<(usize, usize, [Vec<f64>; 6])> = Vec::with_capacity(2);
        let mut size = 0;
        for (i, (grip, at)) in ends.iter().enumerate() {
            if let Some(at) = at {
                slopes.push((6 * i, size, grip.slopes(at)));
                size += 3 * grip.len();
            }
        }
        let mut out = vec![0.0; size * size];
        for (p, first, rows) in &slopes {
            for (q, start, columns) in &slopes {
                for (a, row) in rows.iter().enumerate() {
                    // `whole` on the motion of the second nodes.
                    let mut own = vec![0.0; columns[0].len()];
                    for (b, column) in columns.iter().enumerate() {
                        let k = whole[p + a][q + b];
                        own.iter_mut().zip(column).for_each(|(o, c)| *o += k * c);
                    }
                    for (i, r) in row.iter().enumerate().filter(|x| *x.1 != 0.0) {
                        let to = &mut out[(first + i) * size + start..][..own.len()];
                        to.iter_mut().zip(&own).for_each(|(o, c)| *o += r * c);
                    }
                }
            }
        }
        if let Some(on) = on {
            for (i, (grip, at)) in ends.iter().enumerate() {
                let (Some(at), Some(own)) = (at, slopes.get(i)) else {
                    continue;
                };
                let twist = [0, 1, 2].map(|k| -on[6 * i + 3 + k]);
                grip.bend(at, twist, (&mut out, size, own.1));
            }
        }
        out
    }
}

/// The middles and turnings of both ends alone.
struct Ends([V3; 2], [M3; 2]);

impl Ends {
    fn of(now: &Now) -> Ends {
        let to = now.to.as_ref();
        Ends(
            [now.from.centre, to.map_or([0.0; 3], |b| b.centre)],
            [now.from.turn, to.map_or(UNIT, |b| b.turn)],
        )
    }

    /// Moved or turned a little: `j` counts as the slopes do.
    fn nudged(&self, j: usize, by: f64) -> Ends {
        let (mut places, mut turns) = (self.0, self.1);
        let (end, k) = (j / 6, j % 6);
        if k < 3 {
            places[end][k] += by;
        } else {
            let mut little = [0.0; 3];
            little[k - 3] = by;
            turns[end] = product(&about(little), &turns[end]);
        }
        Ends(places, turns)
    }
}

/// The force on each motion of the two ends.
fn gathered(slopes: &Slopes, force: &Six) -> [f64; 12] {
    let mut out = [0.0; 12];
    for (row, f) in slopes.iter().zip(force) {
        out.iter_mut().zip(row).for_each(|(o, s)| *o += f * s);
    }
    out
}

/// Each motion with a spring of its own.
pub(super) fn apart(stiffness: Six) -> impl Fn(&Six) -> Answer {
    move |motion| {
        let force = std::array::from_fn(|k| stiffness[k] * motion[k]);
        (force, diagonal(stiffness))
    }
}

pub(super) fn diagonal(stiffness: Six) -> [Six; 6] {
    std::array::from_fn(|i| std::array::from_fn(|j| if i == j { stiffness[i] } else { 0.0 }))
}
