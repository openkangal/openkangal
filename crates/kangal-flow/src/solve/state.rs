// SPDX-License-Identifier: AGPL-3.0-or-later
//! Velocity, pressure and what flows through the faces, as they stand between
//! two rounds.

use super::edges::{Edges, Meets};
use super::medium::Medium;
use crate::scheme::{Cells, Gradient, Ways};
use crate::{Place, Start};
use glam::{DMat3, DVec3};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(crate) struct State {
    pub u: Vec<DVec3>,
    pub p: Vec<f64>,
    /// On the pieces of the boundary.
    pub u_at: Vec<DVec3>,
    pub p_at: Vec<f64>,
    /// kg/s through each face towards its second cell. This, not the velocity
    /// in the cells, is what balances exactly.
    pub flux: Vec<f64>,
    /// kg/s out through each piece of the boundary.
    pub flux_out: Vec<f64>,
}

impl State {
    /// At rest inside, with the known velocities at the boundary.
    pub fn at_rest(cells: &Cells, edges: &Edges, medium: &Medium) -> State {
        let mut s = State {
            u: vec![DVec3::ZERO; cells.count()],
            p: vec![0.0; cells.count()],
            u_at: vec![DVec3::ZERO; cells.bounds.len()],
            p_at: vec![0.0; cells.bounds.len()],
            flux: vec![0.0; cells.faces.len()],
            flux_out: vec![0.0; cells.bounds.len()],
        };
        for (i, m) in edges.meets.iter().enumerate() {
            match *m {
                Meets::Velocity(v) | Meets::Wall(v) => {
                    s.u_at[i] = v;
                    s.flux_out[i] = medium.density_at[i] * v.dot(cells.bounds[i].area);
                }
                Meets::Pressure(p) | Meets::Open(p) => s.p_at[i] = p,
                Meets::Slip => {}
            }
        }
        // The level of the pressure to start from: that of the openings.
        let free: Vec<f64> = (edges.meets.iter().zip(&s.p_at))
            .filter(|(m, _)| m.is_free())
            .map(|(_, p)| *p)
            .collect();
        if !free.is_empty() {
            s.p.fill(free.iter().sum::<f64>() / free.len() as f64);
        }
        s
    }

    /// Takes over the values of another computation.
    pub fn begin(
        &mut self,
        cells: &Cells,
        edges: &Edges,
        slopes: &Slopes,
        medium: &Medium,
        start: &Start,
    ) {
        if start.pressure.len() == self.p.len() {
            self.p.clone_from(&start.pressure);
        }
        if start.velocity.len() != self.u.len() {
            return;
        }
        self.u.clone_from(&start.velocity);
        for (i, b) in cells.bounds.iter().enumerate() {
            if edges.meets[i].is_free() {
                self.flux_out[i] = medium.density_at[i] * self.u[b.cell as usize].dot(b.area);
            }
        }
        self.follow_velocity(cells, edges, medium);
        let turn = slopes.velocity(cells, self);
        self.flux = mean_flow(cells, &self.u, &turn);
        (self.flux.iter_mut().zip(&medium.density_face)).for_each(|(f, density)| *f *= density);
    }

    /// The velocity on pieces of the boundary that follow the flow.
    pub fn follow_velocity(&mut self, cells: &Cells, edges: &Edges, medium: &Medium) {
        for (i, c, s) in cells.outer() {
            match edges.meets[i] {
                Meets::Slip => self.u_at[i] = self.u[c] - s.unit * self.u[c].dot(s.unit),
                Meets::Pressure(_) | Meets::Open(_) => {
                    self.u_at[i] = if self.flux_out[i] >= 0.0 {
                        self.u[c]
                    } else {
                        s.unit * (self.flux_out[i] / (medium.density_at[i] * s.size))
                    }
                }
                Meets::Wall(_) | Meets::Velocity(_) => {}
            }
        }
    }

    /// The pressure on the boundary, carried on from the cells where it is
    /// not known.
    pub fn follow_pressure(
        &mut self,
        cells: &Cells,
        edges: &Edges,
        slope: &[DVec3],
        medium: &Medium,
    ) {
        let outlets = self.outlets(cells, edges);
        let carried = |i: usize, c: usize| self.p[c] + slope[c].dot(cells.bounds[i].offset);
        let means = mean_of(cells, edges, &carried);
        let pressed: Vec<Option<f64>> = (cells.outer())
            .map(|(i, c, _)| {
                let mean = means
                    .get(&cells.bounds[i].place)
                    .filter(|_| edges.mean[i])?;
                Some(carried(i, c) - mean)
            })
            .collect();
        for (i, c, s) in cells.outer() {
            let returns = || self.flux_out[i] < 0.0 && outlets.contains(&cells.bounds[i].place);
            match edges.meets[i] {
                Meets::Pressure(p) if edges.mean[i] && self.flux_out[i] >= 0.0 => {
                    // All of it would leave the level of the pressure free.
                    const KEPT: f64 = 0.95;
                    let new = p + KEPT * pressed[i].unwrap_or(0.0);
                    self.p_at[i] += 0.5 * (new - self.p_at[i]);
                }
                Meets::Pressure(p) if !returns() => self.p_at[i] = p,
                Meets::Pressure(p) | Meets::Open(p) => {
                    let density = medium.density_at[i];
                    let out = self.flux_out[i] / (density * s.size);
                    let into = (-out).max(0.0);
                    let grille = edges.loss[i];
                    // Slower where the pressure answers more to what passes.
                    let new = p + 0.5 * density * (grille * out * out.abs() - into * into);
                    self.p_at[i] += 0.5 / (1.0 + grille) * (new - self.p_at[i]);
                }
                _ => self.p_at[i] = self.p[c] + slope[c].dot(cells.bounds[i].offset),
            }
        }
    }

    /// The places of known pressure through which more leaves than enters. An eddy
    /// may draw fluid back in there: it comes from still surroundings. At a fixed
    /// static pressure it would bring as much energy as it likes, and the eddy
    /// would never settle.
    fn outlets(&self, cells: &Cells, edges: &Edges) -> Vec<Place> {
        let mut net: BTreeMap<Place, f64> = BTreeMap::new();
        for (i, b) in cells.bounds.iter().enumerate() {
            if matches!(edges.meets[i], Meets::Pressure(_)) {
                *net.entry(b.place).or_default() += self.flux_out[i];
            }
        }
        net.retain(|_, flux| *flux > 0.0);
        net.into_keys().collect()
    }
}

/// The mean over the area of each end whose pressure is known on average, of what
/// the flow brings there.
fn mean_of(
    cells: &Cells,
    edges: &Edges,
    carried: &dyn Fn(usize, usize) -> f64,
) -> BTreeMap<Place, f64> {
    let mut sums: BTreeMap<Place, [f64; 2]> = BTreeMap::new();
    for (i, c, s) in cells.outer().filter(|(i, ..)| edges.mean[*i]) {
        let own = sums.entry(cells.bounds[i].place).or_default();
        own[0] += carried(i, c) * s.size;
        own[1] += s.size;
    }
    let mean = |(place, [sum, area]): (Place, [f64; 2])| (place, sum / area);
    sums.into_iter().map(mean).collect()
}

/// The push of a pressure on the skin of each cell, over its volume: the mean
/// of its gradient.
pub(crate) fn mean_slope(cells: &Cells, p: &[f64], at: &[f64], slope: &[DVec3]) -> Vec<DVec3> {
    let mut out = vec![DVec3::ZERO; cells.count()];
    for (i, a, b, s) in cells.inner() {
        let here = s.mean(
            p[a] + slope[a].dot(s.shift_from),
            p[b] + cells.to_first(i, slope[b]).dot(s.shift_to),
        );
        let push = cells.faces[i].area * here;
        out[a] += push;
        out[b] -= cells.to_second(i, push);
    }
    for (b, at) in cells.bounds.iter().zip(at) {
        out[b.cell as usize] += b.area * *at;
    }
    out.iter().zip(cells.volume).map(|(o, v)| *o / *v).collect()
}

/// The volume per second through each face, from the velocities in the cells.
pub(crate) fn mean_flow(cells: &Cells, u: &[DVec3], turn: &[DMat3]) -> Vec<f64> {
    (cells.inner())
        .map(|(i, a, b, s)| {
            let there = cells.to_first(i, u[b]) + cells.slope_to_first(i, turn[b]) * s.shift_to;
            s.mean(u[a] + turn[a] * s.shift_from, there)
                .dot(cells.faces[i].area)
        })
        .collect()
}

/// The gradients of velocity and pressure.
pub(crate) struct Slopes {
    velocity: Gradient,
    pressure: Gradient,
}

impl Slopes {
    pub fn new(cells: &Cells, edges: &Edges) -> Slopes {
        let free: Vec<bool> = edges.meets.iter().map(|m| m.is_free()).collect();
        Slopes {
            velocity: Gradient::new(cells, free.iter().map(|f| !f).collect()),
            pressure: Gradient::new(cells, free),
        }
    }

    pub fn velocity(&self, cells: &Cells, s: &State) -> Vec<DMat3> {
        self.velocity.of_vector(cells, &s.u, &s.u_at)
    }

    pub fn pressure(&self, cells: &Cells, p: &[f64], at: &[f64]) -> Vec<DVec3> {
        self.pressure.of(cells, p, at)
    }

    /// The gradients gone through backwards: see [`Gradient::back`].
    pub fn back_velocity(&self, cells: &Cells, by: &[DMat3], v: &mut [DVec3], at: &mut [DVec3]) {
        self.velocity.back_vector(cells, by, v, at);
    }

    pub fn back_pressure(&self, cells: &Cells, by: &[DVec3], v: &mut [f64], at: &mut [f64]) {
        self.pressure.back(cells, by, v, at);
    }

    /// How a number that changes `by` this with both gradients changes with the places of
    /// the cells.
    pub fn back_ways(
        &self,
        cells: &Cells,
        s: &State,
        (turn, slope): (&[DMat3], &[DVec3]),
        by: (&[DMat3], &[DVec3]),
    ) -> Ways {
        let mut out = Ways::none(cells);
        (self.velocity).back_ways(cells, (&s.u, &s.u_at, turn), by.0, &mut out);
        // The pressure as a vector with one part.
        let one = |v: &[f64]| v.iter().map(|v| DVec3::X * *v).collect::<Vec<_>>();
        let row = |v: &[DVec3]| -> Vec<DMat3> {
            (v.iter())
                .map(|v| DMat3::from_cols(DVec3::X * v.x, DVec3::X * v.y, DVec3::X * v.z))
                .collect()
        };
        let (p, p_at) = (one(&s.p), one(&s.p_at));
        (self.pressure).back_ways(cells, (&p, &p_at, &row(slope)), &row(by.1), &mut out);
        out
    }
}
