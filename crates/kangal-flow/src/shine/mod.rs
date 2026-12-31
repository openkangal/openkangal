// SPDX-License-Identifier: AGPL-3.0-or-later
//! Warm walls that shine at each other and take up the sun, beside a flow that carries heat
//! (docs/design/flow-shine.md). Walls are grey and shine evenly to all sides. The gas between
//! them is clear ([`patches`]), or swallows light and gives it off again ([`light`]).

pub(crate) mod light;
mod patches;

pub use patches::Patches;

use crate::scheme::{Cells, Edge};
use crate::{FlowError, Mesh};
use light::Light;
use patches::Thrown;
use std::sync::Arc;

/// Stefan and Boltzmann, W/(m² K⁴).
pub(crate) const SIGMA: f64 = 5.670_374_419e-8;

/// What shines in a case.
#[derive(Clone, Debug, PartialEq)]
pub struct Shine {
    /// Added to the temperatures of the case it makes them absolute.
    pub zero: f64,
    /// What each piece of the boundary (`Mesh::bounds`) is to light.
    pub pieces: Vec<Piece>,
    /// What each piece takes up of the sun, W/m²; empty: there is none.
    pub sun: Vec<f64>,
    pub by: ShineBy,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    /// A wall that sends out and takes up this part of what a black one does.
    Wall(f64),
    /// Black, and as warm as this whatever flows, K: an opening, or what is far away.
    Open(f64),
    /// Throws all back.
    Mirror,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ShineBy {
    /// Through clear gas, from patch to patch.
    Faces(Patches),
    /// Through gas that swallows this part of it on each metre, 1/m.
    Gas(f64),
}

/// What shone, at the end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shone {
    /// W the walls take up of each other, of the openings and of the gas, less what they send.
    pub walls: f64,
    /// W the walls take up of the sun.
    pub sun: f64,
    /// W that leave through openings and into the open.
    pub lost: f64,
    /// W the gas takes up, less what it gives off.
    pub gas: f64,
    /// What does not balance, over all that the walls send out.
    pub off: f64,
}

/// What a piece takes up where it is this warm: `[less, whole]` is `whole - less T`, W/m².
pub(crate) type Straight = [f64; 2];

impl Shine {
    pub(crate) fn check(&self, mesh: &Mesh) -> Result<(), FlowError> {
        let n = mesh.bounds.len();
        let good = |p: &Piece| match p {
            Piece::Wall(e) => (0.0..=1.0).contains(e),
            Piece::Open(t) => *t > 0.0 && t.is_finite(),
            Piece::Mirror => true,
        };
        let by = match &self.by {
            ShineBy::Faces(p) => p.fits(n),
            ShineBy::Gas(a) => *a > 0.0 && a.is_finite(),
        };
        let fits = self.pieces.len() == n && (self.sun.is_empty() || self.sun.len() == n);
        match fits && by && self.pieces.iter().all(good) && mesh.sector.is_none() {
            true => Ok(()),
            false => Err(FlowError::BadInput("what the walls shine")),
        }
    }
}

/// The shine as it goes on beside the rounds of the heat.
pub(crate) struct Shining {
    case: Arc<Shine>,
    /// Of a gas that is not clear.
    light: Option<Light>,
    /// Net into each piece without the sun, W/m², and by how much less for each K it is warmer.
    into: Vec<[f64; 2]>,
    thrown: Thrown,
    /// W the gas takes up.
    gas: f64,
    /// W all walls send out.
    sent: f64,
}

/// What a piece that is this warm, K, is to the light in a gas.
fn seen_by_gas(p: &Piece, t: f64) -> Edge {
    match p {
        Piece::Wall(e) => light::beside(*e, t),
        Piece::Open(t) => light::beside(1.0, *t),
        Piece::Mirror => Edge::Enters(0.0),
    }
}

impl Shining {
    /// `t`: a temperature to begin with, as the case counts them. `cells`: of the fluid.
    pub fn new(case: &Arc<Shine>, cells: &Cells, t: f64) -> Shining {
        let t = (t + case.zero).max(1.0);
        Shining {
            light: match case.by {
                ShineBy::Gas(_) => {
                    let edges: Vec<Edge> = case.pieces.iter().map(|p| seen_by_gas(p, t)).collect();
                    Some(Light::new(cells, &edges, t))
                }
                ShineBy::Faces(_) => None,
            },
            into: vec![[0.0; 2]; case.pieces.len()],
            thrown: Thrown::default(),
            gas: 0.0,
            sent: 0.0,
            case: Arc::clone(case),
        }
    }

    /// Follows the walls and the gas, whose temperatures these are in the cells of the fluid
    /// and on its boundary; gives what light brings to each cell, W/m³, and by how much less
    /// for each K it is warmer. Empty: the gas is clear.
    pub fn round(&mut self, cells: &Cells, [t, at]: [&[f64]; 2]) -> Vec<[f64; 2]> {
        let case = Arc::clone(&self.case);
        // Never below nothing, wherever a round passes.
        let kelvin = |t: &f64| (t + case.zero).max(1.0);
        let warm: Vec<f64> = at.iter().map(kelvin).collect();
        let sizes: Vec<f64> = cells.bound.iter().map(|b| b.size).collect();
        self.sent = (case.pieces.iter().zip(&warm).zip(&sizes))
            .map(|((p, t), size)| match p {
                Piece::Wall(e) => e * SIGMA * t.powi(4) * size,
                _ => 0.0,
            })
            .sum();
        match (&case.by, &mut self.light) {
            (ShineBy::Gas(swallows), Some(light)) => {
                let t: Vec<f64> = t.iter().map(kelvin).collect();
                let pieces = || case.pieces.iter().zip(&warm);
                let edges: Vec<Edge> = pieces().map(|(p, t)| seen_by_gas(p, *t)).collect();
                let brings = light.round(cells, &edges, &vec![*swallows; t.len()], &t);
                self.into = (pieces().zip(&light.entering))
                    .map(|((p, t), entering)| match p {
                        Piece::Wall(e) => [-entering, light::film(*e, *t)],
                        _ => [-entering, 0.0],
                    })
                    .collect();
                let gas = brings.iter().zip(cells.volume).map(|(b, v)| b[0] * v);
                self.gas = gas.sum();
                brings
            }
            (ShineBy::Faces(p), _) => {
                p.follow(&case.pieces, &sizes, &warm, &mut self.thrown);
                self.into = (0..warm.len())
                    .map(|i| p.into(i, &case.pieces, warm[i], &self.thrown))
                    .collect();
                Vec::new()
            }
            (ShineBy::Gas(_), None) => Vec::new(),
        }
    }

    fn sun(&self, i: usize) -> f64 {
        self.case.sun.get(i).copied().unwrap_or(0.0)
    }

    /// What piece `i` takes up, where it had the temperature `at` in the last round.
    pub fn at(&self, i: usize, at: f64) -> Straight {
        match self.case.pieces[i] {
            Piece::Wall(_) => {
                let [q, less] = self.into[i];
                [less, q + self.sun(i) + less * at]
            }
            _ => [0.0; 2],
        }
    }

    /// Does this piece take up anything at all?
    pub fn is_lit(&self, i: usize) -> bool {
        matches!(self.case.pieces[i], Piece::Wall(e) if e > 0.0)
    }

    pub fn shone(&self, cells: &Cells) -> Shone {
        let sum = |of: &dyn Fn(usize) -> f64, wall: bool| -> f64 {
            (self.case.pieces.iter().enumerate())
                .filter(|(_, p)| match p {
                    Piece::Wall(_) => wall,
                    Piece::Open(_) => !wall,
                    Piece::Mirror => false,
                })
                .map(|(i, _)| of(i) * cells.bound[i].size)
                .sum()
        };
        let into = |i: usize| self.into[i][0];
        let mut out = Shone {
            walls: sum(&into, true),
            sun: sum(&|i| self.sun(i), true),
            lost: match &self.case.by {
                ShineBy::Faces(p) => p.lost(&self.thrown),
                ShineBy::Gas(_) => sum(&into, false),
            },
            gas: self.gas,
            off: 0.0,
        };
        let left = out.walls + out.lost + out.gas;
        out.off = left.abs() / self.sent.max(f64::MIN_POSITIVE);
        out
    }
}

/// The condition of a wall that also takes up `[less, whole]`.
pub(crate) fn with_shine(given: Edge, [less, whole]: Straight) -> Edge {
    match given {
        Edge::Enters(own) if less > 0.0 => Edge::Film(less, (own + whole) / less),
        Edge::Enters(own) => Edge::Enters(own + whole),
        Edge::Film(h, outside) if h + less > 0.0 => {
            Edge::Film(h + less, (h * outside + whole) / (h + less))
        }
        // Its temperature is given whatever shines on it, or what is behind it takes that up
        // (`Transport::lit`).
        Edge::Film(..) | Edge::Value(_) | Edge::Joined(_) => given,
    }
}

#[cfg(test)]
#[path = "../shine_tests.rs"]
mod tests;
