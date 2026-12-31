// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turbulence by one of several sets of equations, all with the same laws at walls:
//! `two.rs` holds those for the energy of the fluctuations `k` and the rate `omega` at which
//! it dies away, `quick.rs` one equation for the added viscosity, `stresses.rs` one for each
//! of the six stresses. `bends.rs` corrects them for swirl and corners
//! (docs/design/flow-turbulence.md).

mod away;
mod bends;
mod followed;
mod law;
mod layer;
mod onset;
mod quick;
mod real;
mod stresses;
mod tunable;
mod two;
mod usual;

pub(crate) use away::away;
pub(crate) use bends::{share as bent_share, turning, Goes};
pub(crate) use followed::{Followed, Local, OfPiece};
pub(crate) use law::{friction_velocity, temperature_law, velocity_law};
pub(crate) use real::{Dual, Real};

use crate::fluid::rate as strain;
use crate::scheme::{Carried, Cells, Edge, KeptValue, Means, Pace, Transport};
use crate::{Axis, Corrections, Turbulence};
use glam::{DMat3, DVec3};
use layer::Layer;

/// `k` times `omega` times this dies away.
const BETA_STAR: f64 = 0.09;
/// Of the equations in each round.
const SWEEPS: usize = 3;
const KAPPA: f64 = 0.41;
/// The shear stress of a layer over its density and `k`: the root of `BETA_STAR`.
const SHEARED: f64 = 0.3;
/// The part of a new stress beside the added viscosity that is taken in a round.
const PULL_RELAX: f64 = 0.5;

/// One set of equations.
trait Equations: Send + Sync {
    /// Its values, one after the other.
    fn carried(&self) -> Vec<&Carried>;
    fn carried_mut(&mut self) -> Vec<&mut Carried>;
    /// Its values for a `k` and an `omega` in every cell.
    fn values_of(&self, two: [Vec<f64>; 2]) -> Vec<Vec<f64>>;
    /// One round, and the added viscosity, Pa s.
    fn round(&mut self, a: &Around, w: &Layer, viscosity: &mut [f64]);
    /// `k` and `omega`, or what stands for them.
    fn two(&self) -> [Vec<f64>; 2];
    /// How fast the fluctuations die away, 1/s.
    fn rate(&self) -> &[f64];
    /// The part of `omega` that dies away with itself at a wall.
    fn film(&self) -> f64;
    /// Of two equations, by whose factors; `None`: others.
    fn kind(&self) -> Option<two::Kind> {
        None
    }
    /// The part of the time each cell is turbulent, where it is asked where layers turn so.
    fn share(&self) -> Option<&[f64]> {
        None
    }
    /// The stresses over the density, m²/s², where each has an equation of its own.
    fn stresses(&self) -> Vec<DMat3> {
        Vec::new()
    }
}

/// The turbulence of a flow, whatever its equations.
pub(crate) struct Model {
    equations: Box<dyn Equations>,
    corrections: Corrections,
    /// Of each cell to the nearest wall.
    away: Vec<f64>,
    /// Added viscosity in the cells, Pa s.
    pub viscosity: Vec<f64>,
    /// At each piece of a wall the velocity that measures the layer, m/s.
    pub friction: Vec<f64>,
    /// Stress in the cells beside that of the added viscosity, Pa; empty: there is none.
    pub pull: Vec<DMat3>,
    rough: Vec<f64>,
    /// The flat cells along walls, each with the piece of the wall nearest to it.
    flat: Vec<(u32, u32)>,
    past: Vec<Before>,
    /// How the fluid was stretched in the last round, where the corrections ask for it.
    stretched: Vec<DMat3>,
}

/// The values at an earlier step in time.
struct Before {
    values: Vec<Vec<f64>>,
    density: Vec<f64>,
    stretched: Vec<DMat3>,
}

/// What a round of it begins from.
pub(crate) struct KeptModel {
    values: Vec<KeptValue>,
    viscosity: Vec<f64>,
    friction: Vec<f64>,
    pull: Vec<DMat3>,
}

/// Values of k and omega to begin with.
pub(crate) enum Begin {
    /// Those of another computation, in every cell.
    Known([Vec<f64>; 2]),
    /// Those of a stream, everywhere.
    Stream([f64; 2]),
    /// Those of a layer that this force drives, m/s²: against friction all over
    /// the width of the region.
    Driven(f64),
}

impl Begin {
    fn values(self, away: &[f64]) -> [Vec<f64>; 2] {
        match self {
            Begin::Known(values) => values,
            Begin::Stream(values) => values.map(|v| vec![v; away.len()]),
            Begin::Driven(push) => {
                let size = away.iter().copied().fold(0.0, kangal_field::larger);
                let friction = (push * size).sqrt().max(1e-6);
                let omega = |y: &f64| friction / (BETA_STAR.sqrt() * KAPPA * y.max(0.05 * size));
                [
                    vec![friction * friction / BETA_STAR.sqrt(); away.len()],
                    away.iter().map(omega).collect(),
                ]
            }
        }
    }
}

/// What a round needs from the solver. Lists by cell, face and piece of the
/// boundary.
pub(crate) struct Around<'a> {
    pub cells: &'a Cells<'a>,
    /// The gradient of the velocity, 1/s.
    pub turn: &'a [DMat3],
    pub u: &'a [DVec3],
    /// kg/m³
    pub density: &'a [f64],
    /// Of the fluid itself, Pa s.
    pub viscosity: &'a [f64],
    /// kg/s through the faces and out through the boundary.
    pub flux: &'a [f64],
    pub flux_out: &'a [f64],
    /// The velocity of each piece that is a wall with friction.
    pub walls: &'a [Option<DVec3>],
    /// k and omega of what flows in.
    pub brings: &'a [Vec<f64>; 2],
    pub relax: f64,
    /// Weights of the new and the old values of a step in time.
    pub time: Option<(f64, [f64; 2])>,
    /// The frame each cell is looked at from; empty: all stand still.
    pub frames: &'a [Option<Axis>],
    /// kg/s through each face as its first and its second cell see it; empty: as `flux`.
    pub seen: &'a [[f64; 2]],
    /// By cell, 1/s²: the pull of the weight along the change of the temperature, times the
    /// expansion. Negative where warm lies over cold; empty: it is left out.
    pub lifts: &'a [f64],
}

/// How fast fluid passes a piece of a wall that lies `offset` from it. In what turns as a whole
/// the wall is faster or slower than the fluid only by its place, which rubs at nothing: the
/// law of the wall asks for what one sees who turns along.
pub(crate) fn past_wall(u: DVec3, moves: DVec3, frame: Option<Axis>, offset: DVec3) -> DVec3 {
    u - moves + frame.map_or(DVec3::ZERO, |a| a.rate.cross(offset))
}

impl Around<'_> {
    /// Kinematic, m²/s.
    fn nu(&self, cell: usize) -> f64 {
        self.viscosity[cell] / self.density[cell]
    }

    /// How fast the fluid of a cell passes a piece of a wall that goes at `moves`.
    fn passes(&self, cell: usize, offset: DVec3, moves: DVec3) -> DVec3 {
        let frame = self.frames.get(cell).copied().flatten();
        past_wall(self.u[cell], moves, frame, offset)
    }
}

impl Model {
    /// `rough`: the height of the grains on each piece of a wall, m, `None` for
    /// what is no wall with friction. `nu`: of the fluid itself, m²/s, beside its density.
    pub fn new(
        cells: &Cells,
        (kind, corrections): (Turbulence, Corrections),
        rough: &[Option<f64>],
        (density, nu): (&[f64], &[f64]),
        begin: Begin,
    ) -> Model {
        let walls: Vec<bool> = rough.iter().map(|r| r.is_some()).collect();
        let (away, nearest): (Vec<f64>, Vec<u32>) = away::away(cells, &walls).into_iter().unzip();
        let flat = (nearest.iter().enumerate())
            .filter(|(i, piece)| cells.flat.of(*i).is_some() && **piece != u32::MAX)
            .map(|(i, piece)| (i as u32, *piece))
            .collect();
        let two = begin.values(&away);
        let viscosity = (two[0].iter().zip(&two[1]).zip(density))
            .map(|((k, o), d)| d * k / o)
            .collect();
        let equations: Box<dyn Equations> = match kind {
            Turbulence::Quick => Box::new(quick::Quick::new(cells, &walls, two, nu.to_vec())),
            Turbulence::Stresses => Box::new(stresses::Stresses::new(cells, two)),
            Turbulence::Tunable(t) => {
                Box::new(two::TwoEquations::new(cells, two, two::Kind::Tunable(t)))
            }
            // What has no equations is not computed here (`Turbulence::is_averaged`).
            Turbulence::Laminar | Turbulence::Followed(_) | Turbulence::Sst => {
                let turns = onset::Turns::new(cells, corrections.onset, nearest);
                Box::new(two::TwoEquations::new(cells, two, two::Kind::Usual).turning(turns))
            }
        };
        Model {
            equations,
            corrections,
            away,
            viscosity,
            friction: vec![0.0; rough.len()],
            pull: Vec::new(),
            rough: rough.iter().map(|r| r.unwrap_or(0.0)).collect(),
            flat,
            past: Vec::new(),
            stretched: Vec::new(),
        }
    }

    pub fn fields(&self) -> crate::TurbulentFields {
        let [k, omega] = self.equations.two();
        let single = self.equations.stresses();
        crate::TurbulentFields {
            k,
            omega,
            viscosity: self.viscosity.clone(),
            stresses: single.iter().map(stresses::parts).collect(),
            share: self.equations.share().map_or(Vec::new(), <[f64]>::to_vec),
            bent: 0.0,
        }
    }

    pub fn keep(&self) -> KeptModel {
        KeptModel {
            values: self.equations.carried().iter().map(|v| v.keep()).collect(),
            viscosity: self.viscosity.clone(),
            friction: self.friction.clone(),
            pull: self.pull.clone(),
        }
    }

    /// As it was then.
    pub fn back(&mut self, kept: &KeptModel) {
        for (own, kept) in self.equations.carried_mut().into_iter().zip(&kept.values) {
            own.back(kept);
        }
        self.viscosity.clone_from(&kept.viscosity);
        self.friction.clone_from(&kept.friction);
        self.pull.clone_from(&kept.pull);
    }

    /// `k` and `omega`, or what stands for them.
    pub fn two(&self) -> [Vec<f64>; 2] {
        self.equations.two()
    }

    /// All that says how it answers to a small change of the flow and the walls; `None`: not
    /// known for these equations. `walls`: which pieces are walls with friction.
    pub fn followed(&self, cells: &Cells, walls: &[bool]) -> Option<Followed> {
        let kind = self.equations.kind()?;
        if self.corrections != Corrections::default() {
            return None;
        }
        Some(Followed {
            kind,
            values: self.equations.two(),
            away: away::away(cells, walls),
            friction: self.friction.clone(),
            rough: self.rough.clone(),
        })
    }

    /// How fast the fluctuations in each cell die away, 1/s.
    pub fn rate(&self) -> &[f64] {
        self.equations.rate()
    }

    /// `density`: at this step in time.
    pub fn remember(&mut self, density: &[f64]) {
        let values = self.equations.carried();
        let values = values.iter().map(|v| v.value.clone()).collect();
        self.put_by(values, density);
    }

    /// The same of another k and omega: those of an earlier step, brought here from
    /// other cells (`moving/`).
    pub fn remember_as(&mut self, two: [Vec<f64>; 2], density: &[f64]) {
        let values = self.equations.values_of(two);
        self.put_by(values, density);
    }

    fn put_by(&mut self, values: Vec<Vec<f64>>, density: &[f64]) {
        let before = Before {
            values,
            density: density.to_vec(),
            stretched: self.stretched.clone(),
        };
        self.past.insert(0, before);
        self.past.truncate(2);
    }

    /// The viscosity at the walls that gives them the friction of a turbulent
    /// layer, whatever the distance of the first cell: laminar when that is in
    /// the thin film, by the logarithmic law when it is beyond.
    pub fn at_walls(&mut self, a: &Around, viscosity_at: &mut [f64]) {
        for (i, c, s) in a.cells.outer() {
            let Some(v) = a.walls[i] else {
                viscosity_at[i] = a.viscosity[c] + self.viscosity[c];
                continue;
            };
            let past = a.passes(c, a.cells.bounds[i].offset, v);
            let speed = (past - s.unit * past.dot(s.unit)).length();
            let nu = a.nu(c);
            let star = friction_velocity(speed, s.apart, nu, self.rough[i], self.friction[i]);
            self.friction[i] = star;
            let y = star * s.apart / nu;
            let ratio = if y > 1e-6 {
                y / velocity_law(y, self.rough[i] * star / nu)
            } else {
                1.0
            };
            viscosity_at[i] = a.viscosity[c] * ratio.max(1.0);
        }
    }

    /// One round of its equations, then the added viscosity and what pulls beside it.
    pub fn round(&mut self, a: &Around) {
        let layer = Layer {
            at: layer::wall_cells(a, self.equations.film(), &self.friction, &self.rough),
            film: self.equations.film(),
            away: &self.away,
            friction: &self.friction,
            rough: &self.rough,
            flat: &self.flat,
            past: &self.past,
            bends: self.corrections.bends,
        };
        self.equations.round(a, &layer, &mut self.viscosity);
        if self.corrections.bends {
            self.stretched = a.turn.iter().map(bends::stretch).collect();
        }
        self.follow_pull(a);
    }

    /// The stress beside that of the added viscosity: of the single stresses, or in corners.
    fn follow_pull(&mut self, a: &Around) {
        let single = self.equations.stresses();
        let new: Vec<DMat3> = if !single.is_empty() {
            let each = single.iter().zip(a.turn).enumerate();
            each.map(|(i, (r, turn))| {
                bends::traceless(*r) * -a.density[i]
                    - (*turn + turn.transpose()) * self.viscosity[i]
            })
            .collect()
        } else if self.corrections.corners {
            (a.turn.iter().zip(&self.viscosity))
                .map(|(turn, added)| bends::in_corners(turn) * *added)
                .collect()
        } else {
            return;
        };
        if self.pull.len() != new.len() {
            self.pull = vec![DMat3::ZERO; new.len()];
        }
        for (own, new) in self.pull.iter_mut().zip(new) {
            *own = *own * (1.0 - PULL_RELAX) + new * PULL_RELAX;
        }
    }
}

/// The equation of one value in a round. Lists by cell, `spread` by face.
struct Equation<'a> {
    spread: &'a [f64],
    made: &'a [f64],
    taken: &'a [f64],
    brings: &'a [f64],
    /// Cells whose value is given.
    fixed: Option<&'a [Option<f64>]>,
    /// What is known at the boundary, and how it spreads there; `None`: nothing passes.
    at: Option<(&'a [Edge], &'a [f64])>,
}

impl Equation<'_> {
    /// One round of `field`.
    fn solve(&self, field: &mut Carried, a: &Around, relax: f64) {
        self.solve_as(field, a, relax, true);
    }

    /// `first_order`: robust, and less sharp in what the flow carries.
    fn solve_as(&self, field: &mut Carried, a: &Around, relax: f64, first_order: bool) {
        let bounds = a.cells.bounds.len();
        let (none, still) = (vec![Edge::Enters(0.0); bounds], vec![0.0; bounds]);
        let (edges, spread_out) = self.at.unwrap_or((&none, &still));
        let transport = Transport {
            flux: a.flux,
            seen: a.seen,
            flux_out: a.flux_out,
            spread: self.spread,
            spread_out,
            edges,
            lit: &[],
            brings: self.brings,
            made: self.made,
            taken: self.taken,
            fixed: self.fixed,
            pace: Pace {
                relax,
                follow: 1.0,
                stands: false,
            },
            first_order,
        };
        field.round(a.cells, &transport, Means::Sweeps(SWEEPS));
    }
}

/// k and omega of a stream whose velocity goes up and down by `fluctuation` m/s,
/// with this turbulent over molecular viscosity.
pub(crate) fn brought(nu: f64, fluctuation: f64, ratio: f64) -> [f64; 2] {
    let k = (1.5 * fluctuation * fluctuation).max(1e-12);
    [k, k / (nu * ratio.max(1e-3))]
}

#[cfg(test)]
#[path = "../turbulence_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../turbulence_kinds_tests.rs"]
mod kinds_tests;
