// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flow at a moment that is past, on the cells it was computed on, and what of it is
//! known on the cells of a later moment.
//!
//! Cells away from the walls that move are the same ones and keep their values to the last
//! digit. A cell that was cut anew takes the value of the nearest earlier one, carried to
//! its middle by the gradient there and never beyond what the cells around it have.

use crate::read::Reader;
use crate::solve::{Before, State};
use crate::{Face, Mesh};
use glam::{DMat3, DVec3};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct Kept {
    pub mesh: Arc<Mesh>,
    pub u: Vec<DVec3>,
    pub p: Vec<f64>,
    /// The gradient of the velocity; empty: not known.
    pub turn: Vec<DMat3>,
    /// What passes each face beyond the mean of its cells, m³/s.
    pub beyond: Vec<f64>,
    /// k and omega.
    pub turbulent: Option<[Vec<f64>; 2]>,
}

/// A cell by the digits of its middle and volume.
type Name = [u64; 4];

fn name(mesh: &Mesh, i: usize) -> Name {
    let c = mesh.centre[i];
    [c.x, c.y, c.z, mesh.volume[i]].map(f64::to_bits)
}

/// Where a new cell takes its values from.
enum From {
    Same(u32),
    /// Earlier cells near it with their weights, the nearest first.
    Near(Vec<(u32, f64)>),
}

impl Kept {
    /// The same flow on other cells.
    pub fn onto(&self, mesh: &Arc<Mesh>) -> Kept {
        if Arc::ptr_eq(mesh, &self.mesh) {
            return self.clone();
        }
        let old: HashMap<Name, u32> = (0..self.mesh.fluid)
            .map(|i| (name(&self.mesh, i), i as u32))
            .collect();
        let reader = Reader::new(&self.mesh);
        let from: Vec<From> = (0..mesh.fluid)
            .map(|i| match old.get(&name(mesh, i)) {
                Some(o) => From::Same(*o),
                None => From::Near(reader.around(mesh.centre[i]).0),
            })
            .collect();
        let mean = |v: &[f64]| -> Vec<f64> {
            let one = |f: &From| match f {
                From::Same(o) => v[*o as usize],
                From::Near(all) => all.iter().map(|(o, w)| v[*o as usize] * w).sum(),
            };
            from.iter().map(one).collect()
        };
        let u = from.iter().zip(&mesh.centre);
        Kept {
            u: u.map(|(f, at)| self.velocity(f, *at)).collect(),
            p: mean(&self.p),
            turn: Vec::new(),
            beyond: self.beyond_on(mesh, &from),
            turbulent: self.turbulent.as_ref().map(|t| [mean(&t[0]), mean(&t[1])]),
            mesh: mesh.clone(),
        }
    }

    fn velocity(&self, from: &From, at: DVec3) -> DVec3 {
        let all = match from {
            From::Same(o) => return self.u[*o as usize],
            From::Near(all) => all,
        };
        let Some(nearest) = all.first().map(|a| a.0 as usize) else {
            return DVec3::ZERO;
        };
        let own = self.u[nearest];
        let Some(turn) = self.turn.get(nearest) else {
            return own;
        };
        let start = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let (low, high) =
            (all.iter().map(|a| self.u[a.0 as usize])).fold(start, |a, u| (a.0.min(u), a.1.max(u)));
        (own + *turn * (at - self.mesh.centre[nearest])).clamp(low, high)
    }

    /// Only a face between two cells that stayed knows it.
    fn beyond_on(&self, mesh: &Mesh, from: &[From]) -> Vec<f64> {
        let mut old: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (i, f) in self.mesh.faces.iter().enumerate() {
            old.entry((f.from, f.to)).or_default().push(i);
        }
        let of = |f: &Face| -> Option<f64> {
            let (From::Same(a), From::Same(b)) = (&from[f.from as usize], &from[f.to as usize])
            else {
                return None;
            };
            let find = |pair: (u32, u32), sign: f64| {
                let own = old.get(&pair)?.iter().find(|i| {
                    let off = self.mesh.faces[**i].area * sign - f.area;
                    off.length() < 1e-9 * f.area.length()
                })?;
                Some(sign * self.beyond[*own])
            };
            find((*a, *b), 1.0).or_else(|| find((*b, *a), -1.0))
        };
        mesh.faces.iter().map(|f| of(f).unwrap_or(0.0)).collect()
    }

    /// As the solver takes an earlier step in time.
    pub fn before(&self, density: f64) -> Before {
        let (faces, bounds) = (self.mesh.faces.len(), self.mesh.bounds.len());
        Before {
            state: State {
                u: self.u.clone(),
                p: self.p.clone(),
                u_at: vec![DVec3::ZERO; bounds],
                p_at: vec![0.0; bounds],
                // With a mean of nothing this is what it differs from the mean by.
                flux: self.beyond.iter().map(|b| b * density).collect(),
                flux_out: vec![0.0; bounds],
            },
            mean: vec![0.0; faces],
            density: vec![density; self.mesh.fluid],
            density_face: vec![density; faces],
        }
    }
}

impl crate::Flow {
    /// To begin a computation on other cells from this flow, computed on `own`: after walls
    /// have moved a little.
    pub fn as_start_on(&self, own: &Arc<Mesh>, new: &Arc<Mesh>) -> crate::Start {
        let t = self.turbulence.as_ref();
        let there = Kept {
            mesh: own.clone(),
            u: self.velocity.clone(),
            p: self.pressure.clone(),
            turn: Vec::new(),
            beyond: vec![0.0; own.faces.len()],
            turbulent: t.map(|t| [t.k.clone(), t.omega.clone()]),
        }
        .onto(new);
        let [k, omega] = there.turbulent.unwrap_or_default();
        crate::Start {
            velocity: there.u,
            pressure: there.p,
            k,
            omega,
            ..crate::Start::default()
        }
    }
}
