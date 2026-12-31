// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pressure that makes the flow through the faces balance in every cell.
//!
//! The flow through a face is the mean of its cells plus a term that ties the
//! pressures of the two cells together (Rhie & Chow), without which the
//! pressure of every other cell would be free. What only holds the velocity
//! back, and the steps in time, are taken out of that term (Choi), so the
//! result depends on neither.

use super::edges::Edges;
use super::medium::Medium;
use super::momentum::Momentum;
use super::push::Push;
use super::reach::hold;
use super::state::{mean_flow, mean_slope, Slopes, State};
use crate::linear::{gcr, Elsewhere, Goal, Matrix, Multigrid, Pattern};
use crate::scheme::Cells;
use glam::{DMat3, DVec3};
use std::sync::Arc;

/// Where neighbours alone hold a cell nothing would be left to divide by: at
/// least this part of its own hold is counted.
pub(super) const LEAST_PULL: f64 = 0.01;

pub(crate) struct Pressure {
    pattern: Arc<Pattern>,
    grid: Option<Multigrid>,
    /// Large flows may have it solved on a graphics card.
    elsewhere: Elsewhere,
    goal: Goal,
}

/// Earlier values that still act on the new flow through the faces: a share
/// of what it differed from the mean of the cells.
pub(crate) struct Earlier<'a> {
    pub state: &'a State,
    /// The volume per second from the cells alone.
    pub mean: &'a [f64],
    /// Its weight in the balance of forces, per volume, in each cell.
    pub weight: Box<dyn Fn(usize) -> f64 + 'a>,
    /// The density at the faces then, kg/m³.
    pub density: &'a [f64],
}

/// The matrix of one round with what the pressure does to the velocity.
pub(crate) struct Response<'a> {
    pub momentum: &'a Momentum,
    /// The mean gradient of the pressure that no force balances.
    pub push: &'a [DVec3],
    pub force: &'a Push,
    pub turn: &'a [DMat3],
    pub earlier: Vec<Earlier<'a>>,
    /// By how much the mass of each cell grows, kg/s; empty: not at all.
    pub grows: &'a [f64],
    /// The part of the gradient of the pressure that counts; empty: all.
    pub rises: &'a [f64],
    /// The least part of its own hold a cell is counted with.
    pub least: f64,
}

impl Pressure {
    pub fn new(pattern: &Arc<Pattern>) -> Pressure {
        Pressure {
            pattern: pattern.clone(),
            grid: None,
            elsewhere: Elsewhere::default(),
            goal: Goal {
                part: 0.02,
                rounds: 20,
            },
        }
    }

    /// From now on every cell balances to rounding, not only well enough for the
    /// next round.
    pub fn exact(&mut self) {
        self.goal = Goal {
            part: 1e-7,
            rounds: 60,
        };
    }

    /// Lets go of the levels of cells, which a flow that blew up may have spoilt.
    pub fn forget(&mut self) {
        self.grid = None;
    }

    /// Corrects pressure, velocity and flow. Gives what did not balance
    /// in each cell before, kg/s.
    pub fn correct(
        &mut self,
        cells: &Cells,
        edges: &Edges,
        slopes: &Slopes,
        medium: &Medium,
        s: &mut State,
        r: &Response,
    ) -> Vec<f64> {
        let volume = cells.volume;
        // How easily a cell moves alone, and together with its neighbours.
        let alone: Vec<f64> = (0..volume.len())
            .map(|i| volume[i] / r.momentum.matrix.diag(i))
            .collect();
        let together: Vec<f64> = (0..volume.len())
            .map(|i| {
                volume[i]
                    / r.momentum
                        .row_sum(i)
                        .max(r.least * r.momentum.matrix.diag(i))
            })
            .collect();
        self.predict(cells, edges, medium, s, r, &alone);

        let mut m = Matrix::zero(&self.pattern);
        let mut load = vec![0.0; volume.len()];
        for (i, a, b, shape) in cells.inner() {
            let eases = medium.density_face[i] * shape.mean(together[a], together[b]) * shape.size
                / shape.apart;
            m.add_pair(i, a as u32, b as u32, eases, eases);
            load[a] -= s.flux[i];
            load[b] += s.flux[i];
        }
        for (i, c, shape) in cells.outer() {
            load[c] -= s.flux_out[i];
            if edges.meets[i].is_free() {
                m.add_diag(
                    c,
                    medium.density_at[i] * together[c] * shape.size / shape.apart,
                );
            }
        }
        for (load, grows) in load.iter_mut().zip(r.grows) {
            *load -= grows;
        }
        let off = load.clone();
        let any_free = edges.any_free();
        if !any_free {
            // Only the rounding of the known velocities is left here.
            let mean = load.iter().sum::<f64>() / load.len() as f64;
            load.iter_mut().for_each(|v| *v -= mean);
        }
        let (grid, goal) = (&mut self.grid, self.goal);
        let here = || {
            let mut change = vec![0.0; volume.len()];
            match grid {
                Some(g) => g.refill(&m.values),
                None => *grid = Some(Multigrid::new(m.clone())),
            }
            if let Some(g) = grid {
                gcr(g, &load, &mut change, goal);
            }
            change
        };
        let mut change = self.elsewhere.solve(&m, &load, goal, any_free, here);
        if !any_free {
            let level = change[0];
            change.iter_mut().for_each(|v| *v -= level);
        }
        self.apply(
            cells,
            edges,
            slopes,
            medium,
            s,
            &change,
            (&together, r.rises),
        );
        off
    }

    /// The flow through the faces from the new velocities and the old
    /// pressure.
    fn predict(
        &self,
        cells: &Cells,
        edges: &Edges,
        medium: &Medium,
        s: &mut State,
        r: &Response,
        alone: &[f64],
    ) {
        let mean = mean_flow(cells, &s.u, r.turn);
        for (i, a, b, shape) in cells.inner() {
            let density = medium.density_face[i];
            let ease = shape.mean(alone[a], alone[b]);
            let step = cells.faces[i].step();
            let along = shape
                .mean(r.push[a], cells.to_first(i, r.push[b]))
                .dot(step)
                + r.force.rise[i];
            let mut volume = mean[i] - ease * shape.size / shape.apart * (s.p[b] - s.p[a] - along);
            for e in &r.earlier {
                let weight = shape.mean(alone[a] * (e.weight)(a), alone[b] * (e.weight)(b));
                volume += weight * (e.state.flux[i] / e.density[i] - e.mean[i]);
            }
            s.flux[i] = density * volume;
        }
        for (i, c, shape) in cells.outer() {
            if edges.meets[i].is_free() {
                let (b, density) = (&cells.bounds[i], medium.density_at[i]);
                let along = r.push[c].dot(b.offset) + r.force.rise_out[i];
                let jump = s.p_at[i] - s.p[c] - along;
                s.flux_out[i] =
                    density * (s.u[c].dot(b.area) - alone[c] * shape.size / shape.apart * jump);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply(
        &self,
        cells: &Cells,
        edges: &Edges,
        slopes: &Slopes,
        medium: &Medium,
        s: &mut State,
        change: &[f64],
        (together, rises): (&[f64], &[f64]),
    ) {
        for (i, a, b, shape) in cells.inner() {
            let eases = medium.density_face[i] * shape.mean(together[a], together[b]) * shape.size
                / shape.apart;
            s.flux[i] += eases * (change[a] - change[b]);
        }
        for (i, c, shape) in cells.outer() {
            if edges.meets[i].is_free() {
                s.flux_out[i] +=
                    medium.density_at[i] * together[c] * shape.size / shape.apart * change[c];
            }
        }
        let mut at = vec![0.0; cells.bounds.len()];
        let mut slope = slopes.pressure(cells, change, &at);
        hold(&mut slope, rises);
        for (i, c, _) in cells.outer() {
            if !edges.meets[i].is_free() {
                at[i] = change[c] + slope[c].dot(cells.bounds[i].offset);
            }
        }
        let mean = mean_slope(cells, change, &at, &slope);
        for i in 0..change.len() {
            s.p[i] += change[i];
            s.u[i] -= mean[i] * together[i];
        }
    }
}
