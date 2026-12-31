// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small motions about a state in which faces slide on each other: whether the
//! friction feeds one of them, so that it grows and is heard as a squeal
//! (`docs/design/response-by-modes.md`, "Squeal").
//!
//! Where a node of a joint is pressed with `p` and slides, the push grows with the
//! overlap, and the friction `f p` with the push. So the overlap of one motion
//! drives another: a stiffness without symmetry. Friction that falls with the speed
//! is a damper that feeds; that the friction turns with the way across the sliding
//! is one that takes.

use super::full::spread;
use super::parts::PerPair;
use super::{LoadedError, Subject};
use crate::coupling::contact::{ContactNode, ContactPlan};
use crate::coupling::{Model, Transform};
use crate::system::SolveOptions;
use kangal_linsolve::quadratic::{motions_between, told, DampedMotion, Pull, Quadratic};
use kangal_linsolve::{c64, Coo, Csr, SolveError};
use std::collections::BTreeMap;

/// Slower than this part of the fastest node a node counts as standing.
const STANDS: f64 = 1e-6;
/// Growth below this part of a motion is rounding.
const GROWS: f64 = 1e-6;

/// The state about which the motions are small.
pub struct SquealRequest<'a> {
    /// t/mm³, of every body.
    pub densities: &'a [f64],
    /// As in [`super::FullRequest`].
    pub dampers: &'a [(f64, Vec<f64>)],
    /// mm/s, three for every node of all bodies: how they pass each other, such as a
    /// disc at rest in the mesh that turns. The inertia of the turning is
    /// not counted, so it is for low speeds.
    pub speeds: &'a [f64],
    /// For each contact of the model the pressure at its nodes, numbered over all
    /// bodies, MPa ([`crate::nonlinear::ContactState::pressure`]).
    pub pressed: &'a [Vec<(usize, f64)>],
}

/// The friction at the speed there is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rubs {
    pub friction: f64,
    /// How it changes with the speed, s/mm; below zero it falls.
    pub over_speed: f64,
}

/// Mass and stiffness over the unknowns, with what the faces add.
pub struct Squeal {
    transform: Transform,
    nodes: usize,
    mass: Csr,
    stiffness: Csr,
    pulls: Vec<Pull>,
    /// The push of the faces, and what holds where nothing slides.
    push: Csr,
    /// The friction with the push, for a friction of 1.
    drag: Csr,
    /// A damper along the sliding, for a friction that grows by 1 for each mm/s.
    along: Csr,
    /// One across it, for a friction of 1.
    across: Csr,
}

/// Does it grow by more than rounding?
pub fn squeals(motion: &DampedMotion) -> bool {
    motion.l.re > GROWS * motion.l.norm()
}

/// Sums `size a bᵀ` over the unknowns.
struct Sum(Coo);

type Row = BTreeMap<usize, f64>;

impl Sum {
    fn add(&mut self, size: f64, a: &Row, b: &Row) {
        for (r, x) in a {
            for (c, y) in b {
                self.0.push(*r, *c, size * x * y);
            }
        }
    }
}

/// A motion over the freedoms of nodes as one over the unknowns.
fn over_unknowns(t: &Csr, terms: impl Iterator<Item = (usize, f64)>) -> Row {
    let mut out = Row::new();
    for (freedom, w) in terms {
        for k in t.indptr[freedom]..t.indptr[freedom + 1] {
            *out.entry(t.indices[k] as usize).or_insert(0.0) += w * t.vals[k];
        }
    }
    out
}

fn mix(a: &Row, b: &Row, [x, y]: [f64; 2]) -> Row {
    let mut out: Row = a.iter().map(|(k, v)| (*k, x * v)).collect();
    for (k, v) in b {
        *out.entry(*k).or_insert(0.0) += y * v;
    }
    out
}

impl Squeal {
    /// The contacts of `model` stand as `request` says; its other joints hold.
    pub fn new(
        model: &Model,
        request: &SquealRequest,
        options: &SolveOptions,
    ) -> Result<Squeal, LoadedError> {
        let held = Model {
            contacts: Vec::new(),
            ..model.clone()
        };
        let subject = Subject::Joined(&held);
        subject.check()?;
        let stopped = options.stopped;
        let system = held.assemble_with(stopped)?;
        let nodes: usize = system.meshes.iter().map(|m| m.nodes.len()).sum();
        if request.speeds.len() != 3 * nodes || !request.speeds.iter().all(|v| v.is_finite()) {
            return Err(LoadedError::BadInput("the speeds of the nodes"));
        }
        if request.pressed.len() != model.contacts.len() {
            return Err(LoadedError::BadInput("the pressures of the contacts"));
        }
        let young: Vec<f64> = (model.bodies.iter())
            .map(|b| b.problem.material.e)
            .collect();
        let plans = model.plan_contacts(&system, &young)?;
        let (size, transform) = (system.stiffness.nrows, system.transform);
        let mass = PerPair::mass_of(&subject, request.densities, stopped)?;
        let weighs = transform.reduce_matrix(&spread(&mass, model.bodies.len(), size));
        let stiffness = transform.reduce_matrix(&system.stiffness);
        let mut pulls = Vec::with_capacity(request.dampers.len());
        for (coefficient, along) in request.dampers {
            if along.len() != 3 * nodes {
                return Err(LoadedError::BadInput("the ends of a damper"));
            }
            let mut all = along.clone();
            all.resize(size, 0.0);
            pulls.push(Pull {
                size: *coefficient,
                along: transform.gather(&all),
            });
        }
        let n = weighs.nrows;
        let mut own = [(); 4].map(|()| Sum(Coo::new(n, n)));
        faces(&plans, request, transform.matrix(), &mut own);
        let [push, drag, along, across] = own.map(|s| s.0.to_csr());
        Ok(Squeal {
            transform,
            nodes,
            mass: weighs,
            stiffness,
            pulls,
            push,
            drag,
            along,
            across,
        })
    }

    /// The motions that swing with `range` rad/s, what grows first, at most about
    /// `most` of them; `false`: there may be more. `ratio`: the share of the critical
    /// damping of all bodies.
    pub fn motions(
        &self,
        rubs: Rubs,
        ratio: f64,
        range: [f64; 2],
        most: usize,
        options: &SolveOptions,
    ) -> Result<(Vec<DampedMotion>, bool), LoadedError> {
        let good = rubs.friction >= 0.0 && rubs.friction.is_finite();
        if !(good && rubs.over_speed.is_finite() && ratio >= 0.0 && ratio.is_finite()) {
            return Err(LoadedError::BadInput("the friction"));
        }
        let times = |a: &Csr, by: f64| {
            let mut out = a.clone();
            out.vals.iter_mut().for_each(|v| *v *= by);
            out
        };
        let damping = times(&self.along, rubs.over_speed);
        let damping = damping.sum(&times(&self.across, rubs.friction));
        let parts = [&self.stiffness, &self.push, &self.drag];
        let all = Quadratic::new(&self.mass, Some(&damping), &parts, self.pulls.clone())?;
        if all.bytes() > options.memory {
            return Err(SolveError::TooLarge(all.bytes()).into());
        }
        let one = c64::new(1.0, 0.0);
        let own = c64::new(1.0, 2.0 * ratio);
        let equations = all.with(&[own, one, c64::new(rubs.friction, 0.0)])?;
        let (found, complete) = motions_between(&equations, range, most, options.stopped)?;
        Ok((told(found, equations.is_real()), complete))
    }

    /// A motion of the nodes, three numbers for each: its real and imaginary part.
    pub fn shape(&self, motion: &DampedMotion) -> [Vec<f64>; 2] {
        let part = |of: fn(&c64) -> f64| {
            let own: Vec<f64> = motion.shape.iter().map(of).collect();
            let mut u = self.transform.expand_change(&own);
            u.truncate(3 * self.nodes);
            u
        };
        [part(|v| v.re), part(|v| v.im)]
    }
}

/// How far the two faces move against each other at a node: `0` into each other,
/// `1` and `2` along two ways across that, by the freedoms of the nodes.
fn row(node: &ContactNode, way: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
    let of = move |(n, w): &(usize, [[f64; 3]; 3])| {
        let (n, w) = (*n, w[way]);
        [0, 1, 2].map(|k| (3 * n + k, w[k]))
    };
    node.weights.iter().flat_map(of)
}

/// The speed with which the faces slide at a node, in its two ways.
fn sliding(node: &ContactNode, speeds: &[f64]) -> [f64; 2] {
    [1, 2].map(|way| row(node, way).map(|(i, w)| w * speeds[i]).sum())
}

fn fastest(speeds: &[f64]) -> f64 {
    let all = speeds.chunks_exact(3).map(length);
    kangal_field::largest(all)
}

fn length(v: &[f64]) -> f64 {
    v.iter().map(|v| v * v).sum::<f64>().sqrt()
}

/// The friction of steady sliding as forces, for the state the motions are about.
pub struct Drag {
    plans: Vec<ContactPlan>,
    nodes: usize,
}

impl Drag {
    pub fn new(model: &Model, stopped: &dyn Fn() -> bool) -> Result<Drag, LoadedError> {
        let held = Model {
            contacts: Vec::new(),
            ..model.clone()
        };
        let system = held.assemble_with(stopped)?;
        let young: Vec<f64> = (model.bodies.iter())
            .map(|b| b.problem.material.e)
            .collect();
        Ok(Drag {
            plans: model.plan_contacts(&system, &young)?,
            nodes: system.meshes.iter().map(|m| m.nodes.len()).sum(),
        })
    }

    /// On every node of all bodies, three each, with `friction` where the faces are
    /// `pressed` and slide; `speeds` and `pressed` as in [`SquealRequest`].
    pub fn forces(
        &self,
        speeds: &[f64],
        pressed: &[Vec<(usize, f64)>],
        friction: f64,
    ) -> Result<Vec<f64>, LoadedError> {
        if speeds.len() != 3 * self.nodes || pressed.len() != self.plans.len() {
            return Err(LoadedError::BadInput("the speeds and pressures of faces"));
        }
        let mut out = vec![0.0; speeds.len()];
        let least = STANDS * fastest(speeds);
        for (plan, pressed) in self.plans.iter().zip(pressed) {
            let pressed: BTreeMap<usize, f64> = pressed.iter().copied().collect();
            for node in &plan.nodes {
                let p = pressed.get(&node.node).copied().unwrap_or(0.0);
                let way = sliding(node, speeds);
                let speed = way[0].hypot(way[1]);
                if p <= 0.0 || speed <= least {
                    continue;
                }
                for (k, v) in way.into_iter().enumerate() {
                    // Against the sliding.
                    let force = -friction * p * node.area * v / speed;
                    for (i, w) in row(node, k + 1) {
                        out[i] += force * w;
                    }
                }
            }
        }
        Ok(out)
    }
}

/// What every pressed node adds: push, drag, damping along and across.
fn faces(plans: &[ContactPlan], request: &SquealRequest, t: &Csr, out: &mut [Sum; 4]) {
    let fastest = fastest(request.speeds);
    for (plan, pressed) in plans.iter().zip(request.pressed) {
        let pressed: BTreeMap<usize, f64> = pressed.iter().copied().collect();
        for node in &plan.nodes {
            let p = pressed.get(&node.node).copied().unwrap_or(0.0);
            if p <= 0.0 {
                continue;
            }
            let over = |way: usize| over_unknowns(t, row(node, way));
            let [push, a, b] = [over(0), over(1), over(2)];
            let way = sliding(node, request.speeds);
            let speed = way[0].hypot(way[1]);
            let area = node.area;
            out[0].add(area * plan.springs.across, &push, &push);
            if speed <= STANDS * fastest {
                for held in [&a, &b] {
                    out[0].add(area * plan.springs.along, held, held);
                }
                continue;
            }
            let [x, y] = way.map(|v| v / speed);
            let (along, across) = (mix(&a, &b, [x, y]), mix(&a, &b, [-y, x]));
            out[1].add(area * plan.springs.across, &along, &push);
            out[2].add(area * p, &along, &along);
            out[3].add(area * p / speed, &across, &across);
        }
    }
}

#[cfg(test)]
#[path = "squeal_tests.rs"]
mod tests;
