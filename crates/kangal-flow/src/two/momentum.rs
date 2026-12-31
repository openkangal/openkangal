// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the masses carry with them, and what the fluids rub. The mass through a face is that
//! of the liquid and the gas that passed it, so a light cell never gets the push of a heavy
//! one without its mass (Rudman 1998): that keeps water under air stable.

use super::advect::Passed;
use super::rims::Rim;
use super::state::{Room, State};
use crate::linear::{gcr, sweep, Goal, Matrix, Multigrid, Pattern};
use crate::parallel;
use crate::scheme::Gradient;
use glam::{DMat3, DVec3};
use std::sync::Arc;

/// Up to this many times the weight of a cell in its friction a few sweeps are enough.
const LOOSE: f64 = 5.0;
const SWEPT: f64 = 1e-7;
/// Friction taken at the start of a step moves no more than this part of a cell's mass.
const EARLY: f64 = 0.1;

pub(super) struct Carrier {
    gradient: Gradient,
    pattern: Arc<Pattern>,
}

/// How thick the fluid is, Pa s: by cell, and at each piece of the boundary.
pub(super) struct Rubs {
    pub inside: Vec<f64>,
    pub at_walls: Vec<f64>,
}

impl Rubs {
    /// Of the two fluids by their shares.
    pub fn even(room: &Room, share: &[f64]) -> Rubs {
        let (l, g) = (room.case.liquid.viscosity, room.case.gas.viscosity);
        let inside: Vec<f64> = (share.iter())
            .map(|s| g + (l - g) * s.clamp(0.0, 1.0))
            .collect();
        let at_walls = (room.cells.bounds.iter())
            .map(|b| inside[b.cell as usize])
            .collect();
        Rubs { inside, at_walls }
    }
}

impl Carrier {
    pub fn new(room: &Room, pattern: &Arc<Pattern>) -> Carrier {
        let all = vec![true; room.cells.bounds.len()];
        Carrier {
            gradient: Gradient::new(&room.cells, all),
            pattern: pattern.clone(),
        }
    }

    /// How the velocity changes with the place.
    pub fn slopes(&self, room: &Room, s: &State) -> Vec<DMat3> {
        let at: Vec<DVec3> = (0..room.cells.bounds.len())
            .map(|k| at_rim(room, s, k))
            .collect();
        self.gradient.of_vector(&room.cells, &s.velocity, &at)
    }

    /// The velocity after the masses moved on, before anything pushes them. `density`: that
    /// after the step.
    pub fn carried(
        &self,
        room: &Room,
        s: &State,
        slopes: &[DMat3],
        passed: &Passed,
        density: &[f64],
        step: f64,
    ) -> Vec<DVec3> {
        let cells = &room.cells;
        let (l, g) = (room.case.liquid.density, room.case.gas.density);
        let mass = |liquid: f64, all: f64| l * liquid + g * (all - liquid);
        let carried: Vec<DVec3> = parallel::collect(cells.faces.len(), 60, |f| {
            let (face, shape) = (&cells.faces[f], &cells.face[f]);
            let volume = s.through[f] * step;
            let (from, to, way, part) = match volume >= 0.0 {
                true => (face.from, face.to, face.step(), shape.second),
                false => (face.to, face.from, -face.step(), 1.0 - shape.second),
            };
            let (from, to) = (from as usize, to as usize);
            let ahead = s.velocity[to] - s.velocity[from];
            let behind = slopes[from] * way * 2.0 - ahead;
            let crossed = (volume.abs() / (shape.size * shape.apart)).min(1.0);
            let more = harmonic(ahead, behind) * (part * (1.0 - crossed));
            (s.velocity[from] + more) * mass(passed.faces[f], volume)
        });
        let ends: Vec<DVec3> = parallel::collect(cells.bounds.len(), 30, |k| {
            let volume = s.out[k] * step;
            let at = match volume > 0.0 {
                true => s.velocity[cells.bounds[k].cell as usize],
                false => cells.bound[k].unit * (s.out[k] / cells.bound[k].size),
            };
            at * mass(passed.bounds[k], volume)
        });
        parallel::collect(cells.count(), 80, |c| {
            let mut sum = s.velocity[c] * s.density[c] * cells.volume[c];
            for (f, second) in cells.skin.faces(c) {
                sum += if second { carried[f] } else { -carried[f] };
            }
            for k in cells.skin.bounds(c) {
                sum -= ends[k];
            }
            sum / (density[c] * cells.volume[c])
        })
    }

    /// What friction makes of `velocity` over a step, taken at its end so that any step is
    /// stable.
    pub fn rubbed(
        &self,
        room: &Room,
        rubs: &Rubs,
        slopes: &[DMat3],
        density: &[f64],
        velocity: Vec<DVec3>,
        step: f64,
    ) -> Vec<DVec3> {
        let cells = &room.cells;
        let of = |c: usize| rubs.inside[c];
        if rubs.inside.iter().all(|v| *v == 0.0) {
            return velocity;
        }
        let mut m = Matrix::zero(&self.pattern);
        let mut known: Vec<DVec3> = (0..cells.count())
            .map(|c| velocity[c] * (density[c] * cells.volume[c]))
            .collect();
        for (f, a, b, shape) in cells.inner() {
            // Two layers one behind the other: the thinner one gives way.
            let (va, vb) = (of(a), of(b));
            let both = match va > 0.0 && vb > 0.0 {
                true => 1.0 / (shape.second / va + (1.0 - shape.second) / vb),
                false => 0.0,
            };
            let rub = step * both * shape.size / shape.apart;
            m.add_pair(f, a as u32, b as u32, rub, rub);
            if va != vb {
                // Where the viscosity changes, its other half does not cancel out.
                let turned = shape.mean(slopes[a], slopes[b]).transpose();
                // It is taken at the start of the step, so no more of it than stays stable.
                let light = (density[a] * cells.volume[a]).min(density[b] * cells.volume[b]);
                let calm = (EARLY * light / rub.max(f64::MIN_POSITIVE)).min(1.0);
                let push = turned * cells.faces[f].area * (step * both * calm);
                known[a] += push;
                known[b] -= push;
            }
        }
        for (k, c, shape) in cells.outer() {
            if room.rims[k] == Rim::Sticks {
                let rub = step * rubs.at_walls[k] * shape.size / shape.apart;
                m.add_diag(c, rub);
                known[c] += shape.unit * (rub * velocity[c].dot(shape.unit));
            }
        }
        let stiff = (0..cells.count())
            .map(|c| m.diag(c) / (density[c] * cells.volume[c]))
            .fold(0.0, kangal_field::larger);
        for c in 0..cells.count() {
            m.add_diag(c, density[c] * cells.volume[c]);
        }
        let mut out = velocity;
        if stiff <= LOOSE {
            let per = (stiff / (1.0 + stiff)).powi(2).max(1e-12);
            let rounds = (SWEPT.ln() / per.ln()).ceil().clamp(1.0, 60.0) as usize;
            (0..rounds).for_each(|_| sweep(&m, &known, &mut out));
            return out;
        }
        let grid = Multigrid::new(m);
        for k in 0..3 {
            let b: Vec<f64> = known.iter().map(|v| v[k]).collect();
            let mut x: Vec<f64> = out.iter().map(|v| v[k]).collect();
            let goal = Goal {
                part: SWEPT,
                rounds: 60,
            };
            gcr(&grid, &b, &mut x, goal);
            out.iter_mut().zip(x).for_each(|(v, x)| v[k] = x);
        }
        out
    }
}

/// The velocity at a piece of the boundary.
fn at_rim(room: &Room, s: &State, k: usize) -> DVec3 {
    let shape = &room.cells.bound[k];
    let own = s.velocity[room.cells.bounds[k].cell as usize];
    match room.rims[k] {
        Rim::Sticks => DVec3::ZERO,
        Rim::Slides => own - shape.unit * own.dot(shape.unit),
        _ if s.out[k] < 0.0 => shape.unit * (s.out[k] / shape.size),
        _ => own,
    }
}

/// Between two changes of one sign the mean that leans to the smaller one, else none.
fn harmonic(a: DVec3, b: DVec3) -> DVec3 {
    let of = |a: f64, b: f64| {
        if a * b > 0.0 {
            2.0 * a * b / (a + b)
        } else {
            0.0
        }
    };
    DVec3::new(of(a.x, b.x), of(a.y, b.y), of(a.z, b.z))
}
