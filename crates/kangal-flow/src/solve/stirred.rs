// SPDX-License-Identifier: AGPL-3.0-or-later
//! The turbulence of the fluid: what its equations need, taken from the case and the state.

use super::edges::{Edges, Meets};
use super::medium::Medium;
use super::passing::Passing;
use super::state::State;
use super::zones::ZoneShares;
use crate::scheme::Cells;
use crate::turbulence::{brought, Around, Begin, Model};
use crate::{Case, Condition, Entering, Fluid, Motion, Start};
use glam::{DMat3, DVec3};

/// The flow a round of the turbulence is computed in.
pub(crate) struct Within<'a> {
    pub state: &'a State,
    /// The flow as each cell sees it.
    pub passing: &'a Passing,
    pub medium: &'a Medium,
    pub zones: &'a ZoneShares,
    /// The gradient of the velocity.
    pub turn: &'a [DMat3],
    /// See `Around::lifts`.
    pub lifts: &'a [f64],
}

pub(crate) struct Stirred {
    pub model: Model,
    /// The velocity of each piece that is a wall with friction.
    walls: Vec<Option<DVec3>>,
    entering: Vec<Entering>,
}

impl Stirred {
    pub fn new(
        cells: &Cells,
        edges: &Edges,
        case: &Case,
        medium: &Medium,
        known: Start,
    ) -> Stirred {
        let walls: Vec<Option<DVec3>> = (edges.meets.iter())
            .map(|m| match m {
                Meets::Wall(v) => Some(*v),
                _ => None,
            })
            .collect();
        let rough: Vec<Option<f64>> = (cells.bounds.iter().zip(&walls))
            .map(|(b, wall)| wall.map(|_| roughness(case, b.place)))
            .collect();
        let n = cells.count();
        let begin = if known.k.len() == n && known.omega.len() == n {
            Begin::Known([known.k, known.omega])
        } else {
            begin(cells, edges, case)
        };
        let own = medium.viscosity.iter().zip(&medium.density);
        let nu: Vec<f64> = own
            .map(|(viscosity, density)| viscosity / density)
            .collect();
        let kind = (case.turbulence, case.corrections);
        Stirred {
            model: Model::new(cells, kind, &rough, (&medium.density, &nu), begin),
            walls,
            entering: edges.entering.clone(),
        }
    }

    /// The walls sweep through the room with the velocities `edges` has now.
    pub fn moves(&mut self, edges: &Edges) {
        for (own, m) in self.walls.iter_mut().zip(&edges.meets) {
            if let (Some(own), Meets::Wall(v)) = (own, m) {
                *own = *v;
            }
        }
    }

    /// One round; sets the viscosity at the boundary. The part taken of the new
    /// values, and the weights of a step in time, stand together.
    pub fn round(
        &mut self,
        cells: &Cells,
        within: &Within,
        (relax, time): (f64, Option<(f64, [f64; 2])>),
        viscosity_at: &mut [f64],
    ) {
        let (s, medium) = (within.state, within.medium);
        let (k, omega) = (self.entering.iter().zip(&s.u_at).enumerate())
            .map(|(i, (e, u))| {
                let nu = medium.viscosity_at[i] / medium.density_at[i];
                <(f64, f64)>::from(brought(nu, e.turbulence * u.length(), e.viscosity_ratio))
            })
            .unzip();
        let around = Around {
            cells,
            turn: within.turn,
            frames: within.zones.frames(),
            seen: &within.passing.seen,
            lifts: within.lifts,
            u: &s.u,
            density: &medium.density,
            viscosity: &medium.viscosity,
            flux: &s.flux,
            flux_out: &within.passing.out,
            walls: &self.walls,
            brings: &[k, omega],
            relax,
            time,
        };
        self.model.at_walls(&around, viscosity_at);
        self.model.round(&around);
        self.model.at_walls(&around, viscosity_at);
    }
}

fn roughness(case: &Case, place: crate::Place) -> f64 {
    match case.condition(place) {
        Some(Condition::Wall(w)) if w.motion != Motion::Slip => w.roughness,
        _ => 0.0,
    }
}

/// Values to start from: those that enter, or for a driven flow those of its
/// friction.
fn begin(cells: &Cells, edges: &Edges, case: &Case) -> Begin {
    let fastest = (edges.meets.iter().zip(&edges.entering))
        .filter_map(|(m, e)| match m {
            Meets::Velocity(v) => Some((v.length(), e)),
            _ => None,
        })
        .max_by(|a, b| a.0.total_cmp(&b.0));
    let Fluid {
        density, viscosity, ..
    } = case.fluid;
    match fastest {
        Some((speed, e)) => Begin::Stream(brought(
            viscosity / density,
            e.turbulence * speed,
            e.viscosity_ratio,
        )),
        // Pressures at the ends push as well: over the length of the region.
        None => {
            let push = pressure_span(edges) / span(cells);
            Begin::Driven(case.drive.length().max(push) / density)
        }
    }
}

fn pressure_span(edges: &Edges) -> f64 {
    let (low, high) = (edges.meets.iter())
        .filter_map(|m| match m {
            Meets::Pressure(p) | Meets::Open(p) => Some(*p),
            _ => None,
        })
        .fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p), h.max(p)));
    (high - low).max(0.0)
}

fn span(cells: &Cells) -> f64 {
    let (low, high) = (cells.centre.iter())
        .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), c| {
            (l.min(*c), h.max(*c))
        });
    (high - low).length().max(1e-12)
}
