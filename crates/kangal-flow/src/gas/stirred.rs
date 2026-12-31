// SPDX-License-Identifier: AGPL-3.0-or-later
//! The turbulence of a gas: what its equations need, taken from the state of the gas.

use super::edges::{Edges, Meets};
use super::point::{Five, Point};
use super::slopes::Slopes;
use super::{GasCase, GasCondition};
use crate::scheme::Cells;
use crate::turbulence::{brought, Around, Begin, Model};
use crate::{Axis, Place, Start, Turbulence};
use glam::{DMat3, DVec3};

/// Part of the new values taken in each round of a steady flow.
const RELAX: f64 = 0.7;

pub(super) struct Stirred {
    pub model: Model,
    /// At the pieces of the boundary, Pa s: gives walls their friction.
    pub viscosity_at: Vec<f64>,
    walls: Vec<Option<DVec3>>,
    slope: Vec<DMat3>,
    /// The frame each cell is looked at from, where the region turns.
    frames: Vec<Option<Axis>>,
}

/// What passes: kg/s through the faces, and all through the boundary.
pub(super) type Passes<'a> = (&'a [f64], &'a [Five]);

impl Stirred {
    /// `None` in a laminar flow.
    pub fn new(
        cells: &Cells,
        edges: &Edges,
        case: &GasCase,
        now: &[Point],
        known: Start,
    ) -> Option<Stirred> {
        if case.turbulence == Turbulence::Laminar {
            return None;
        }
        let walls: Vec<Option<DVec3>> = (edges.meets.iter())
            .map(|m| match m {
                Meets::Wall {
                    moves,
                    sticks: true,
                    ..
                } => Some(*moves),
                _ => None,
            })
            .collect();
        let rough: Vec<Option<f64>> = (cells.bounds.iter().zip(&walls))
            .map(|(b, wall)| wall.map(|_| roughness(case, b.place)))
            .collect();
        let density: Vec<f64> = now.iter().map(|q| q.density(&case.gas)).collect();
        let n = now.len();
        let begin = if known.k.len() == n && known.omega.len() == n {
            Begin::Known([known.k, known.omega])
        } else {
            begin(edges, case, now)
        };
        let own = now.iter().zip(&density);
        let nu: Vec<f64> = own
            .map(|(q, density)| case.gas.viscosity_at(q.temperature) / density)
            .collect();
        let kind = (case.turbulence, case.corrections);
        Some(Stirred {
            model: Model::new(cells, kind, &rough, (&density, &nu), begin),
            frames: if case.turning.is_some() {
                vec![case.turning; n]
            } else {
                Vec::new()
            },
            viscosity_at: vec![0.0; walls.len()],
            walls,
            slope: vec![DMat3::ZERO; n],
        })
    }

    /// One round. `time`: the weights of a step in time.
    pub fn round(
        &mut self,
        cells: &Cells,
        case: &GasCase,
        edges: &Edges,
        (now, at, slopes): (&[Point], &[Point], &Slopes),
        (flux, out): Passes,
        time: Option<(f64, [f64; 2])>,
    ) {
        let gas = &case.gas;
        let density: Vec<f64> = now.iter().map(|q| q.density(gas)).collect();
        let viscosity: Vec<f64> = (now.iter())
            .map(|q| gas.viscosity_at(q.temperature))
            .collect();
        let velocity: Vec<DVec3> = now.iter().map(|q| q.velocity).collect();
        for (to, s) in self.slope.iter_mut().zip(&slopes.all) {
            *to = s.velocity;
        }
        let flux_out: Vec<f64> = out.iter().map(|f| f.mass).collect();
        let (k, omega) = (edges.entering.iter().zip(at).zip(&cells.bounds))
            .map(|((e, q), b)| {
                let c = b.cell as usize;
                let nu = viscosity[c] / density[c];
                let speed = e.turbulence * q.velocity.length();
                <(f64, f64)>::from(brought(nu, speed, e.viscosity_ratio))
            })
            .unzip();
        let around = Around {
            cells,
            turn: &self.slope,
            u: &velocity,
            density: &density,
            viscosity: &viscosity,
            flux,
            flux_out: &flux_out,
            walls: &self.walls,
            brings: &[k, omega],
            relax: if time.is_some() { 1.0 } else { RELAX },
            time,
            frames: &self.frames,
            // What passes the faces is told as those that turn see it.
            seen: &[],
            lifts: &[],
        };
        self.model.at_walls(&around, &mut self.viscosity_at);
        self.model.round(&around);
        self.model.at_walls(&around, &mut self.viscosity_at);
    }
}

fn roughness(case: &GasCase, place: Place) -> f64 {
    match case.condition(place) {
        Some(GasCondition::Wall(w)) => w.roughness,
        _ => 0.0,
    }
}

/// Values to start from: those of a stream as fast as the pressures of the case
/// can make it, with the turbulence of the first opening.
fn begin(edges: &Edges, case: &GasCase, now: &[Point]) -> Begin {
    let q = now[0];
    let sound = q.sound(&case.gas);
    let opening = (edges.meets.iter().zip(&edges.entering)).find_map(|(m, e)| match m {
        Meets::Wall { .. } => None,
        Meets::Stream(s) => Some((s.velocity.length(), e)),
        _ => Some((0.3 * sound, e)),
    });
    let nu = case.gas.viscosity_at(q.temperature) / q.density(&case.gas);
    match opening {
        Some((speed, e)) => Begin::Stream(brought(nu, e.turbulence * speed, e.viscosity_ratio)),
        None => Begin::Stream(brought(nu, 0.01 * sound, 10.0)),
    }
}
