// SPDX-License-Identifier: AGPL-3.0-or-later
//! Matrices of the bodies beside their stiffness: the mass, the stress, the
//! turning, pressures that turn with their faces. They act on the displacements
//! of all nodes in global axes.

use super::following::Turning;
use super::{LoadedError, Subject};
use crate::assembly::Graph;
use crate::coupling::masses::AddedMass;
use crate::directions::Laws;
use crate::geometric::{self, Prestress};
use crate::mass;
use kangal_field::Mesh;
use kangal_linsolve::{Block, BlockCsr, Csr};

/// A matrix of every body with one number per pair of nodes, the same in all
/// three directions.
pub(super) struct PerPair {
    bodies: Vec<Csr>,
    /// Beside the bodies, over all freedoms: only of a mass.
    beside: AddedMass,
}

impl PerPair {
    pub fn mass(
        meshes: &[&Mesh],
        densities: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<PerPair, LoadedError> {
        let sound = |d: &f64| *d > 0.0 && d.is_finite();
        if densities.len() != meshes.len() || !densities.iter().all(sound) {
            return Err(LoadedError::BadInput("the densities"));
        }
        let of = |(m, d): (&&Mesh, &f64)| mass::assemble(m, *d, &Graph::of(m)?, stopped);
        let bodies = meshes.iter().zip(densities).map(of);
        Ok(PerPair {
            bodies: bodies.collect::<Result<_, _>>()?,
            beside: AddedMass::default(),
        })
    }

    /// The mass of `subject`: of its bodies, its points and what is spread
    /// over its nodes.
    pub fn mass_of(
        subject: &Subject,
        densities: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<PerPair, LoadedError> {
        let mut out = PerPair::mass(&subject.meshes(), densities, stopped)?;
        if let Subject::Joined(model) = subject {
            out.beside = model.added_mass()?;
        }
        Ok(out)
    }

    /// Is there a mass beside those of the bodies?
    pub fn has_more(&self) -> bool {
        !self.beside.is_empty()
    }

    /// The geometric stiffness of `state`, one for each body.
    pub fn stress(
        meshes: &[&Mesh],
        laws: &[Laws],
        state: &[Prestress],
        stopped: &dyn Fn() -> bool,
    ) -> Result<PerPair, LoadedError> {
        if state.len() != meshes.len() {
            return Err(LoadedError::BadInput("not every body has its state"));
        }
        let bodies = (meshes.iter().zip(laws).zip(state))
            .map(|((m, laws), s)| geometric::assemble(m, laws, s, &Graph::of(m)?, stopped));
        Ok(PerPair {
            bodies: bodies.collect::<Result<_, _>>()?,
            beside: AddedMass::default(),
        })
    }

    /// `y = A x`; what comes after the nodes (points of joints) gets zero
    /// unless it has a mass.
    pub fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.fill(0.0);
        let mut first = 0;
        for a in &self.bodies {
            let end = first + 3 * a.nrows;
            let (x, y) = (&x[first..end], &mut y[first..end]);
            for (r, y) in y.chunks_exact_mut(3).enumerate() {
                for k in a.indptr[r]..a.indptr[r + 1] {
                    let at = 3 * a.indices[k] as usize;
                    (0..3).for_each(|i| y[i] += a.vals[k] * x[at + i]);
                }
            }
            first = end;
        }
        let beside = y.iter_mut().zip(x).zip(&self.beside.at);
        beside.for_each(|((y, x), m)| *y += m * x);
    }

    /// The sum of all entries: of a mass matrix the mass.
    pub fn total(&self) -> f64 {
        self.bodies.iter().flat_map(|a| &a.vals).sum::<f64>() + self.beside.total
    }
}

/// What is added to the stiffness: matrices with one number per pair, each
/// with the block of three directions it goes with.
#[derive(Default)]
pub(super) struct Added<'a> {
    terms: Vec<(&'a PerPair, Block)>,
    /// Over all freedoms of joined bodies.
    whole: Vec<&'a Csr>,
    pressed: Option<&'a Turning>,
}

/// The same in all directions.
pub(super) const EVEN: Block = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

impl<'a> Added<'a> {
    pub fn push(&mut self, part: &'a PerPair, directions: Block) {
        self.terms.push((part, directions));
    }

    /// The pressures that turn with their faces, beside the stress they make.
    pub fn press(&mut self, turning: &'a Turning) {
        self.pressed = Some(turning);
    }

    /// What the turning takes from the stiffness; `mass`: that of the bodies.
    pub fn soften(&mut self, softening: &'a Softening, mass: Option<&'a PerPair>) {
        match (softening, mass) {
            (Softening::Even(block), Some(mass)) => self.push(mass, *block),
            (Softening::Whole(all), _) => self.whole.push(all),
            _ => {}
        }
    }

    /// The sum for body `b`; `None` when nothing is added.
    pub fn of_body(&self, b: usize) -> Option<BlockCsr> {
        let first = &self.terms.first()?.0.bodies[b];
        let mut out = BlockCsr::zero(first.indptr.clone(), first.indices.clone());
        for (part, directions) in &self.terms {
            // All have the structure of the graph of the body.
            for (block, v) in out.vals.iter_mut().zip(&part.bodies[b].vals) {
                block
                    .iter_mut()
                    .zip(directions)
                    .for_each(|(o, d)| *o += v * d);
            }
        }
        if let Some(turning) = self.pressed {
            turning.add_blocks(b, &mut out);
        }
        Some(out)
    }

    /// The sum for the masses beside the bodies and for all freedoms at once.
    /// Of the mass itself only a part that is the same in all directions can
    /// be added for them.
    pub fn beside(&self) -> Option<Csr> {
        let some = self.terms.iter().filter(|t| t.0.has_more());
        let each = some.map(|(part, directions)| part.beside.diagonal(directions[0]));
        let whole = self.whole.iter().map(|a| (*a).clone());
        each.chain(whole).reduce(|a, b| a.sum(&b))
    }
}

/// What the turning of the bodies takes from their stiffness, as
/// [`Prestress::pull`] says it: a mass that moves out is pulled further out.
pub(super) enum Softening {
    None,
    /// The mass times this between the directions: one body, or copies of one.
    Even(Block),
    /// Over all freedoms of joined bodies, with the masses beside them.
    Whole(Csr),
}

impl Softening {
    pub fn of(
        subject: &Subject,
        densities: &[f64],
        state: &[Prestress],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Softening, LoadedError> {
        if let Subject::Joined(model) = subject {
            let all = model.softening(&subject.meshes(), densities, state, stopped)?;
            return Ok(all.map_or(Softening::None, Softening::Whole));
        }
        Ok(match state.first() {
            Some(s) if s.turns() => Softening::Even(s.pull),
            _ => Softening::None,
        })
    }

    /// Adds it times `x` to `y`, over all freedoms.
    pub fn add(&self, mass: Option<&PerPair>, x: &[f64], y: &mut [f64]) {
        let mut own = vec![0.0; x.len()];
        match (self, mass) {
            (Softening::Even(block), Some(mass)) => {
                mass.apply(x, &mut own);
                for (y, m) in y.chunks_exact_mut(3).zip(own.chunks_exact(3)) {
                    for (i, y) in y.iter_mut().enumerate() {
                        *y += (0..3).map(|k| block[3 * i + k] * m[k]).sum::<f64>();
                    }
                }
            }
            (Softening::Whole(all), _) => {
                all.matvec(x, &mut own);
                y.iter_mut().zip(own).for_each(|(y, own)| *y += own);
            }
            _ => {}
        }
    }
}
