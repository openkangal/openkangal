// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that do not bend: all their nodes follow one place and one turning.
//! The turning is split into turns about the own axes of the body, each exact, so
//! what nothing pushes keeps its moment of momentum to rounding. Design:
//! `docs/design/impact.md`, "Rigid bodies".

use crate::bodies::{Bodies, State};
use crate::bond::{speed_of, Driven};
use crate::turn::{about, axes_of, transposed, turned_by, M3, UNIT};
use crate::vec3::{add, add_to, cross, dot, scale, sub, unit, V3};
use crate::{ImpactError, Study};
use kangal_response::Curve;

/// A direction of a node that is held or driven.
struct Row {
    /// In the list of the nodes of the body.
    node: usize,
    direction: V3,
    driven: Driven,
    last: f64,
}

pub(crate) struct Rigid {
    first: usize,
    /// From the middle of the mass to every node, at the start.
    arms: Vec<V3>,
    /// With that of what follows its nodes.
    mass: f64,
    /// About its own axes, the rows of `axes`, at the start.
    inertia: V3,
    axes: M3,
    centre: V3,
    /// Its turning since the start.
    turn: M3,
    /// Momentum, and moment of momentum about the middle, both in space.
    momentum: V3,
    spin: V3,
    held: Vec<Row>,
}

/// A motion the supports ask for: of the middle and turning, of length 1 by the
/// mass; how fast now and in the step before.
struct Asked {
    way: [V3; 2],
    speeds: [f64; 2],
}

impl Rigid {
    /// Takes the nodes of body `b` over from `bodies`: they have no mass of their
    /// own from then on.
    pub fn new(
        study: &Study,
        bodies: &mut Bodies,
        state: &State,
        b: usize,
    ) -> Result<Rigid, ImpactError> {
        let (first, nodes) = (bodies.solids[b].first, bodies.solids[b].nodes);
        let own = first..first + nodes;
        let masses: Vec<f64> = own.clone().map(|n| bodies.inertia[n]).collect();
        let mass: f64 = masses.iter().sum();
        let mut start = [0.0; 3];
        for (n, m) in own.clone().zip(&masses) {
            add_to(&mut start, bodies.at(state, n), m / mass);
        }
        let arms: Vec<V3> = own
            .clone()
            .map(|n| sub(bodies.at(state, n), start))
            .collect();
        let mut matrix = [[0.0; 3]; 3];
        let (mut momentum, mut spin) = ([0.0; 3], [0.0; 3]);
        for ((n, m), r) in own.clone().zip(&masses).zip(&arms) {
            for (i, row) in matrix.iter_mut().enumerate() {
                for (j, v) in row.iter_mut().enumerate() {
                    let same = if i == j { dot(*r, *r) } else { 0.0 };
                    *v += m * (same - r[i] * r[j]);
                }
            }
            add_to(&mut momentum, state.v[n], *m);
            add_to(&mut spin, cross(*r, state.v[n]), *m);
        }
        let (axes, inertia) = axes_of(matrix);
        if !inertia.iter().all(|i| *i > 0.0 && i.is_finite()) {
            return Err(ImpactError::Input("a rigid body needs a volume"));
        }
        for n in own {
            bodies.led[n] = std::mem::take(&mut bodies.inertia[n]);
        }
        let mut held = Vec::new();
        for h in study.holds.iter().filter(|h| h.body == b) {
            let direction = unit(h.direction).ok_or(ImpactError::Input(
                "a hold needs a direction that is not zero",
            ))?;
            if h.node as usize >= nodes {
                return Err(ImpactError::Input("a held node is not in the mesh"));
            }
            held.push(Row {
                node: h.node as usize,
                direction,
                driven: Driven::of(study, h)?,
                last: 0.0,
            });
        }
        Ok(Rigid {
            first,
            arms,
            mass,
            inertia,
            axes,
            centre: start,
            turn: UNIT,
            momentum,
            spin,
            held,
        })
    }

    /// `v` in space along the own axes of the body.
    fn seen(&self, v: V3) -> V3 {
        turned_by(&self.axes, turned_by(&transposed(&self.turn), v))
    }

    /// `v` along the own axes in space.
    fn back(&self, v: V3) -> V3 {
        turned_by(&self.turn, turned_by(&transposed(&self.axes), v))
    }

    /// The turning, rad/s, that has the moment of momentum `h`.
    fn turning(&self, h: V3) -> V3 {
        let own = self.seen(h);
        self.back([0, 1, 2].map(|k| own[k] / self.inertia[k]))
    }

    /// The moment of momentum of the turning `w`.
    fn moment(&self, w: V3) -> V3 {
        let own = self.seen(w);
        self.back([0, 1, 2].map(|k| own[k] * self.inertia[k]))
    }

    fn arm(&self, node: usize) -> V3 {
        turned_by(&self.turn, self.arms[node])
    }

    /// Lets `force` and the weight act for `time`, then what holds the body, and
    /// gives its nodes their speeds: the push of the supports and their work.
    /// `when`: the time now, and the step it belongs to.
    pub fn kick(
        &mut self,
        (time, gravity): (f64, V3),
        force: &[V3],
        (curves, when): (&[Curve], (f64, [f64; 2])),
        v: &mut [V3],
    ) -> (V3, f64) {
        for (i, f) in force[self.first..][..self.arms.len()].iter().enumerate() {
            if *f != [0.0; 3] {
                add_to(&mut self.momentum, *f, time);
                let moment = cross(self.arm(i), *f);
                add_to(&mut self.spin, moment, time);
            }
        }
        add_to(&mut self.momentum, gravity, time * self.mass);
        let out = self.hold(curves, when);
        self.tell(v);
        out
    }

    /// Gives the body what its supports ask for. The directions are made
    /// independent of each other first; six are the most.
    pub fn hold(&mut self, curves: &[Curve], (now, step): (f64, [f64; 2])) -> (V3, f64) {
        let mut asked: Vec<Asked> = Vec::new();
        let mut rows = std::mem::take(&mut self.held);
        for row in &mut rows {
            let wanted = speed_of(row.driven, curves, now, step);
            let speeds = [wanted, std::mem::replace(&mut row.last, wanted)];
            if asked.len() == 6 {
                continue;
            }
            let turning = cross(self.arm(row.node), row.direction);
            let mut own = Asked {
                way: [scale(row.direction, 1.0 / self.mass), self.turning(turning)],
                speeds,
            };
            let along = |way: &[V3; 2]| dot(row.direction, way[0]) + dot(turning, way[1]);
            let whole = along(&own.way);
            for a in &asked {
                let part = along(&a.way);
                add_to(&mut own.way[0], a.way[0], -part);
                add_to(&mut own.way[1], a.way[1], -part);
                own.speeds
                    .iter_mut()
                    .zip(a.speeds)
                    .for_each(|(s, a)| *s -= part * a);
            }
            let left = along(&own.way);
            if left > 1e-9 * whole {
                let by = 1.0 / left.sqrt();
                asked.push(Asked {
                    way: own.way.map(|w| scale(w, by)),
                    speeds: own.speeds.map(|s| s * by),
                });
            }
        }
        self.held = rows;
        let (mut push, mut work) = ([0.0; 3], 0.0);
        for a in &asked {
            let has = dot(a.way[0], self.momentum) + dot(a.way[1], self.spin);
            let more = a.speeds[0] - has;
            let given = scale(a.way[0], more * self.mass);
            add_to(&mut self.momentum, given, 1.0);
            let moment = self.moment(a.way[1]);
            add_to(&mut self.spin, moment, more);
            add_to(&mut push, given, 1.0);
            work += more * 0.5 * (a.speeds[0] + a.speeds[1]);
        }
        (push, work)
    }

    /// Gives the nodes the speeds of the body.
    pub fn tell(&self, v: &mut [V3]) {
        let speed = scale(self.momentum, 1.0 / self.mass);
        let turning = self.turning(self.spin);
        for (i, v) in v[self.first..][..self.arms.len()].iter_mut().enumerate() {
            *v = add(speed, cross(turning, self.arm(i)));
        }
    }

    /// Goes and turns for `step`. The nodes get their new places and the mean
    /// speeds that led there.
    pub fn drift(&mut self, step: f64, places: &[V3], state: &mut State) {
        add_to(&mut self.centre, self.momentum, step / self.mass);
        // Half, half, whole, half, half: the error falls with the square of the
        // step.
        for (k, part) in [(0, 0.5), (1, 0.5), (2, 1.0), (1, 0.5), (0, 0.5)] {
            let own = self.seen(self.spin);
            let axis = self.back(UNIT[k]);
            let by = about(scale(axis, part * step * own[k] / self.inertia[k]));
            self.turn = square(&crate::turn::times(&by, &self.turn));
        }
        for (i, x) in places[self.first..][..self.arms.len()].iter().enumerate() {
            let n = self.first + i;
            let now = sub(add(self.centre, self.arm(i)), *x);
            state.v[n] = scale(sub(now, state.u[n]), 1.0 / step);
            state.u[n] = now;
        }
    }

    /// Slows it down to the part `kept` of its speed.
    pub fn slow(&mut self, kept: f64) {
        self.momentum = scale(self.momentum, kept);
        self.spin = scale(self.spin, kept);
    }

    /// The moment of momentum and the turning.
    #[cfg(test)]
    pub fn spinning(&self) -> (V3, V3) {
        (self.spin, self.seen(self.turning(self.spin)))
    }

    /// The mass that a push along `n` at node `i` meets.
    #[cfg(test)]
    pub fn met(&self, i: usize, n: V3) -> f64 {
        let s = cross(self.arm(i), n);
        1.0 / (1.0 / self.mass + dot(s, self.turning(s)))
    }
}

/// `m`, a turning but for rounding, made square again.
fn square(m: &M3) -> M3 {
    let x = unit(m[0]).unwrap_or(UNIT[0]);
    let mut y = m[1];
    add_to(&mut y, x, -dot(m[1], x));
    let y = unit(y).unwrap_or(UNIT[1]);
    [x, y, cross(x, y)]
}

/// The step when nothing bends and no wave sets it: `speed` is the largest of a
/// node, `facet` the smallest side, `pieces` those of all tables.
pub(crate) fn step_of_rigid(end: f64, facet: f64, speed: f64, pieces: usize) -> f64 {
    /// Steps of a run, those of each piece of a table, and the part of a facet a
    /// node may go.
    const STEPS: f64 = 2000.0;
    const OF_PIECE: usize = 20;
    const PART: f64 = 0.02;
    let even = end / (STEPS + (OF_PIECE * pieces) as f64);
    match speed > 0.0 {
        true => even.min(PART * facet / speed),
        false => even,
    }
}

#[cfg(test)]
#[path = "rigid_tests.rs"]
mod tests;
