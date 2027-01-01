// SPDX-License-Identifier: AGPL-3.0-or-later
//! The balance of forces in each cell: its equation, and a new velocity from
//! it under the present pressure.

use super::edges::{Edges, Meets};
use super::friction::slip;
use super::medium::Medium;
use super::mirrors::Mirrors;
use super::reach::{self, Reach};
use super::state::State;
use super::zones::ZoneShares;
use crate::fluid::Fluids;
use crate::linear::{gcr, sweep, Goal, Matrix, Multigrid, Pattern};
use crate::parallel;
use crate::scheme::Cells;
use glam::{DMat3, DVec3};
use std::sync::Arc;

/// Friction spreads evenly in all directions and needs much less holding back
/// than what the flow carries.
pub(super) const FRICTION_RELAX: f64 = 0.2;
/// A round sweeps until this part of the error is left, or this often.
const SWEPT: f64 = 0.05;
const SWEEPS: usize = 12;
/// A plug between thin layers moves as one, which no sweep finds: such a balance is solved
/// over groups of cells. After so many rounds they are formed anew, for the layers move.
const GROUPED: usize = 10;
const WHOLE: Goal = Goal {
    part: 0.01,
    rounds: 20,
};

pub(crate) struct Momentum {
    pub matrix: Matrix,
    pub load: Vec<DVec3>,
    /// The share of the diagonal that only holds the new value back.
    pub held: Vec<f64>,
    mirrors: Mirrors,
    /// The part of the gradient that counts in what each cell carries on.
    counts: Vec<f64>,
    /// Of a fluid whose viscosity follows its shear: the groups of cells, and for how many
    /// rounds they have served.
    groups: Option<(Multigrid, usize)>,
}

/// What the balance is made with, besides the state.
pub(crate) struct Forces<'a> {
    pub medium: &'a Medium,
    pub edges: &'a Edges,
    pub zones: &'a ZoneShares,
    /// Viscosity at the faces and at the boundary, molecular and turbulent.
    pub viscosity: &'a [f64],
    pub viscosity_at: &'a [f64],
    /// The viscosity differs from place to place.
    pub uneven: bool,
    /// The viscosity at walls follows the law of a layer, or the temperature.
    pub by_law: bool,
    /// How strongly the forces of zones hold the velocity, per volume.
    pub holds: &'a [f64],
    /// The share of time steps by cell, over its volume: added to the diagonal, and the load.
    pub inertia: Option<(&'a [f64], &'a [DVec3])>,
    /// Stress in the cells beside that of the viscosity, Pa; empty: there is none.
    pub pull: &'a [DMat3],
    pub relax: f64,
    /// How much of the friction holds back, against what the flow carries.
    pub rubs: f64,
    /// Of a steady flow: how long each cell needs at least to follow, s.
    pub pause: Option<&'a [f64]>,
    /// Weight of the straight mean in the value convection takes at a face, the
    /// rest being the value carried on from upstream.
    pub straight: f64,
    pub first_order: bool,
    /// By face the part that comes from upstream, the rest being the plain half of its cells;
    /// empty: `straight` says it.
    pub upstream: &'a [f64],
    pub reach: Reach,
}

/// What a face between two cells adds to their equations.
#[derive(Clone, Copy, Default)]
struct Across {
    rubs: f64,
    /// The flow through it as the first and the second cell see it, kg/s.
    seen: [f64; 2],
    /// What of it enters each cell.
    carried: [f64; 2],
    load: [DVec3; 2],
}

impl Across {
    /// `counts`: the part of the gradient that counts in each cell; empty: all of it.
    fn new(
        cells: &Cells,
        s: &State,
        f: &Forces,
        (turn, counts): (&[DMat3], &[f64]),
        i: usize,
    ) -> Across {
        let (face, shape) = (&cells.faces[i], &cells.face[i]);
        let (a, b) = (face.from as usize, face.to as usize);
        let rubs = f.viscosity[i] * shape.size / shape.apart;
        // Seen from a turning cell the flow through its faces is another.
        let seen = f.zones.seen(i, s.flux[i], f.medium.density_face[i]);
        // All as the first cell sees it, which differs across the sides of a sector.
        let (here, there) = (s.u[a], cells.to_first(i, s.u[b]));
        let far = cells.slope_to_first(i, turn[b]);
        let near = (turn[a] * shape.shift_from, far * shape.shift_to);
        let mut force = (near.1 - near.0) * rubs;
        if f.uneven {
            let mean = turn[a] * (1.0 - shape.second) + far * shape.second;
            force += mean.transpose() * face.area * f.viscosity[i];
        }
        let mut load = [force, -force];
        if !f.first_order {
            let straight = shape.mean(here + near.0, there + near.1);
            let part = |cell: usize| counts.get(cell).copied().unwrap_or(1.0);
            let more = |seen: f64| {
                let (up, on) = if seen >= 0.0 {
                    (here, turn[a] * face.start * part(a))
                } else {
                    (there, far * face.end * part(b))
                };
                let value = match f.upstream.get(i) {
                    None => (straight - up) * f.straight + on * (1.0 - f.straight),
                    // Not weighted by the distances: only so is no energy made.
                    Some(part) => ((here + there) * 0.5 - up) * (1.0 - part) + on * *part,
                };
                value * seen
            };
            load[0] -= more(seen[0]);
            load[1] += more(seen[1]);
        }
        let carried = [(-seen[0]).max(0.0), seen[1].max(0.0)];
        if cells.turns(i) {
            // The matrix takes the neighbour as it sees itself: the rest is known from
            // the last round.
            load[0] += (there - s.u[b]) * (rubs + carried[0]);
            load[1] = cells.to_second(i, load[1])
                + (cells.to_second(i, here) - here) * (rubs + carried[1]);
        }
        Across {
            rubs,
            seen,
            carried,
            load,
        }
    }
}

impl Momentum {
    pub fn new(pattern: &Arc<Pattern>) -> Momentum {
        Momentum {
            matrix: Matrix::zero(pattern),
            load: vec![DVec3::ZERO; pattern.rows()],
            held: vec![0.0; pattern.rows()],
            mirrors: Mirrors::default(),
            counts: Vec::new(),
            groups: None,
        }
    }

    /// Lets go of what followed the flow from round to round.
    pub fn forget(&mut self) {
        self.counts.clear();
        self.groups = None;
    }

    /// Sets the equations up with the present values. `turn`: the gradient of
    /// the velocity, `push`: the mean gradient of the pressure that no
    /// force balances.
    pub fn set_up(&mut self, cells: &Cells, s: &State, f: &Forces, turn: &[DMat3], push: &[DVec3]) {
        self.matrix.clear();
        self.mirrors.clear();
        let mut carried = vec![0.0; cells.count()];
        let mut rubbed = vec![0.0; cells.count()];
        for (i, load) in self.load.iter_mut().enumerate() {
            *load = -push[i] * cells.volume[i];
        }
        self.inner(cells, s, f, turn, &mut carried, &mut rubbed);
        self.outer(cells, s, f, turn, &mut carried, &mut rubbed);
        self.pulled(cells, f);
        if let Some((weight, load)) = f.inertia {
            for (i, (own, more)) in self.load.iter_mut().zip(load).enumerate() {
                self.matrix.add_diag(i, weight[i] * cells.volume[i]);
                *own += *more * cells.volume[i];
            }
        }
        let hold = 1.0 / f.relax - 1.0;
        for i in 0..cells.count() {
            self.held[i] = hold * (carried[i] + f.rubs * rubbed[i]) + f.holds[i] * cells.volume[i];
            if let Some(pause) = f.pause {
                self.held[i] += f.medium.density[i] * cells.volume[i] / pause[i];
            }
        }
    }

    fn inner(
        &mut self,
        cells: &Cells,
        s: &State,
        f: &Forces,
        turn: &[DMat3],
        carried: &mut [f64],
        rubbed: &mut [f64],
    ) {
        if !f.first_order {
            reach::follow(
                &mut self.counts,
                reach::parts(cells, f.edges, s, turn, f.reach),
            );
        }
        let counts = &self.counts;
        let across = parallel::collect(cells.faces.len(), 200, |i| {
            Across::new(cells, s, f, (turn, counts), i)
        });
        for (i, f) in cells.faces.iter().enumerate() {
            let (a, b, x) = (f.from as usize, f.to as usize, &across[i]);
            self.matrix.add_pair(
                i,
                f.from,
                f.to,
                x.rubs + x.carried[0],
                x.rubs + x.carried[1],
            );
            carried[a] += x.carried[0].max(0.5 * x.seen[0].abs());
            carried[b] += x.carried[1].max(0.5 * x.seen[1].abs());
            rubbed[a] += x.rubs;
            rubbed[b] += x.rubs;
            self.load[a] += x.load[0];
            self.load[b] += x.load[1];
        }
    }

    fn outer(
        &mut self,
        cells: &Cells,
        s: &State,
        f: &Forces,
        turn: &[DMat3],
        carried: &mut [f64],
        rubbed: &mut [f64],
    ) {
        for (i, c, shape) in cells.outer() {
            let rub = f.viscosity_at[i] * shape.size / shape.apart;
            let near = turn[c] * shape.shift;
            let across = shape.unit * s.u[c].dot(shape.unit);
            match f.edges.meets[i] {
                Meets::Wall(v) => {
                    self.matrix.add_diag(c, rub);
                    rubbed[c] += rub;
                    self.load[c] += (s.u[c] - slip(shape, s.u[c], &turn[c], v, f.by_law)) * rub;
                }
                Meets::Slip => {
                    self.load[c] -= across * (2.0 * rub);
                    self.mirrors.add(c, shape.unit, 2.0 * rub);
                }
                Meets::Velocity(v) => {
                    self.matrix.add_diag(c, rub);
                    rubbed[c] += rub;
                    self.load[c] += (v - near) * rub;
                }
                Meets::Pressure(_) | Meets::Open(_) => {}
            }
            // Nothing passes a wall. Pieces of a round one that stands still, cut beside a blade,
            // lean out of the round: seen from cells that turn they would take fluid in at rest,
            // and brake like paddles.
            if !f.edges.meets[i].is_opening() {
                continue;
            }
            let density = f.medium.density_at[i];
            let enters = (-f.zones.seen_out(i, s.flux_out[i], density)).max(0.0);
            self.matrix.add_diag(c, enters);
            carried[c] += enters;
            self.load[c] += s.u_at[i] * enters;
        }
    }

    /// What the stresses beside the viscosity pull at each cell. At a wall they are nothing, for
    /// there the fluctuations end and the law of the wall tells the friction; at a mirror only
    /// what stands square to it is left.
    fn pulled(&mut self, cells: &Cells, f: &Forces) {
        if f.pull.is_empty() {
            return;
        }
        for (i, a, b, s) in cells.inner() {
            let there = cells.slope_to_first(i, f.pull[b]);
            let pulls = s.mean(f.pull[a], there) * cells.faces[i].area;
            self.load[a] += pulls;
            self.load[b] -= cells.to_second(i, pulls);
        }
        for (i, c, s) in cells.outer() {
            let pulls = f.pull[c] * cells.bounds[i].area;
            self.load[c] += match f.edges.meets[i] {
                Meets::Wall(_) => DVec3::ZERO,
                Meets::Slip => s.unit * pulls.dot(s.unit),
                Meets::Velocity(_) | Meets::Pressure(_) | Meets::Open(_) => pulls,
            };
        }
    }

    /// The sum over all cells of the force that is not balanced, N.
    pub fn off(&self, u: &[DVec3]) -> f64 {
        parallel::sum(u.len(), 60, |i| self.left(u, i))
    }

    /// The same for each fluid.
    pub fn off_by(&self, u: &[DVec3], fluids: &Fluids) -> Vec<f64> {
        if fluids.kinds.len() == 1 {
            return vec![self.off(u)];
        }
        let left = parallel::collect(u.len(), 60, |i| self.left(u, i));
        let mut out = vec![0.0; fluids.kinds.len()];
        for (i, left) in left.into_iter().enumerate() {
            out[fluids.number(i)] += left;
        }
        out
    }

    /// What does not balance in a cell, N.
    fn left(&self, u: &[DVec3], i: usize) -> f64 {
        let p = &self.matrix.pattern;
        let made: DVec3 = (p.row(i))
            .map(|k| u[p.cols[k] as usize] * self.matrix.values[k])
            .sum();
        (self.load[i] - made).length()
    }

    /// Holds the new values back and solves for them; `whole`: to the end, not only far
    /// enough for a fluid that is as thick everywhere.
    pub fn solve(&mut self, u: &mut [DVec3], whole: bool) {
        for (i, u) in u.iter().enumerate() {
            self.matrix.add_diag(i, self.held[i]);
            self.load[i] += *u * self.held[i];
        }
        if whole {
            for (c, own) in self.mirrors.whole() {
                self.matrix.add_diag(c, own);
                self.load[c] += u[c] * own;
            }
            return self.solve_whole(u);
        }
        if !self.mirrors.is_empty() {
            let until = (SWEPT, SWEEPS, true);
            return self.mirrors.solve(&self.matrix, &self.load, u, until);
        }
        let first = self.off(u);
        for _ in 0..SWEEPS {
            sweep(&self.matrix, &self.load, u);
            if self.off(u) <= SWEPT * first {
                break;
            }
        }
    }

    fn solve_whole(&mut self, u: &mut [DVec3]) {
        match &mut self.groups {
            Some((grid, served)) if *served < GROUPED => {
                grid.refill(&self.matrix.values);
                *served += 1;
            }
            groups => *groups = Some((Multigrid::new(self.matrix.clone()), 0)),
        }
        let Some((grid, _)) = &self.groups else {
            return;
        };
        for way in 0..3 {
            let load: Vec<f64> = self.load.iter().map(|l| l[way]).collect();
            let mut new: Vec<f64> = u.iter().map(|u| u[way]).collect();
            gcr(grid, &load, &mut new, WHOLE);
            u.iter_mut().zip(new).for_each(|(u, v)| u[way] = v);
        }
    }

    /// What is left of the diagonal of a cell when its neighbours move with
    /// it: how hard it is to move them all.
    pub fn row_sum(&self, i: usize) -> f64 {
        let p = &self.matrix.pattern;
        p.row(i).map(|k| self.matrix.values[k]).sum()
    }
}
