// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part and the air or liquid it holds, swinging together: the pressure
//! pushes the walls and the walls move the fluid. Design:
//! `docs/design/sound.md`, "Together with what it holds".
//!
//! With `ks` and `ms` of the part, `L` of the wet faces, `a` = the gradients
//! over the density and `mp` = the compression (and the weight of a free
//! surface), the two equations
//!
//! `ks u = w² ms u + L p`, `a p = w² (mp p + Lᵀ u)`
//!
//! become one with symmetric matrices when the pressure on the right is
//! replaced by the second and the second is multiplied by `mp a⁻¹`:
//!
//! `[ks 0; 0 mp] x = w² ([ms 0; 0 0] + [L; mp] a⁻¹ [Lᵀ mp]) x`.
//!
//! Only the three sparse matrices `ks`, `mp` and `a` are factorised. Where the
//! fluid cannot get out, `a` leaves the mean pressure open; it follows from
//! the volume the walls leave, `1 (Lᵀ u + mp p) = 0`, which all vectors are
//! made to keep.

mod fluid;
mod wet;

pub use wet::{Walls, Wet};

use crate::room::Faces;
use crate::{SoundError, Space};
use fluid::Fluid;
use kangal_linsolve::{largest_pairs, Pencil, SolveError};
use std::f64::consts::TAU;

/// The equations of the part over its unknowns. It must be held.
pub trait Elastic {
    fn size(&self) -> usize;
    /// `y = K x`.
    fn stiffness(&self, x: &[f64], y: &mut [f64]);
    /// `y = M x`.
    fn mass(&self, x: &[f64], y: &mut [f64]);
    /// `K⁻¹ b`.
    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError>;
    /// The displacements of the nodes, three for each.
    fn expand(&self, x: &[f64]) -> Vec<f64>;
    /// Forces on the nodes as forces on the unknowns.
    fn gather(&self, forces: &[f64]) -> Vec<f64>;
}

/// The fluid beside the part.
#[derive(Clone, Copy, Debug)]
pub struct Filling<'a> {
    pub space: &'a Space<'a>,
    /// Where it touches the part. All other faces are rigid.
    pub wet: &'a Wet,
    /// Nodes where the pressure is zero: a surface open to the air.
    pub open: &'a [u32],
    /// A surface open to the air that sloshes, with the acceleration of
    /// gravity across it.
    pub surface: Option<(&'a Faces, f64)>,
}

/// One mode of the two together.
#[derive(Clone, Debug)]
pub struct Common {
    pub frequency: f64,
    /// Three for each node of the part.
    pub displacement: Vec<f64>,
    /// At the nodes of the space, to the same scale.
    pub pressure: Vec<f64>,
    /// The part of the elastic energy that is in the part and not in the
    /// fluid: near 1 the part swings and the fluid only adds mass, near 0 the
    /// fluid rings.
    pub in_part: f64,
    /// What is left of the equations over their parts.
    pub remainder: f64,
}

struct Both<'a> {
    part: &'a dyn Elastic,
    fluid: Fluid,
    wet: &'a Wet,
    /// For each closed space the volume its walls and its pressure leave, and
    /// what they answer to it, made so that the products are the unit matrix.
    kept: Vec<(Vec<f64>, Vec<f64>)>,
}

/// The `count` lowest modes, by rising frequency.
pub fn common_modes(
    part: &dyn Elastic,
    filling: &Filling,
    count: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Common>, SoundError> {
    let space = filling.space;
    if filling.wet.fluid_nodes() != space.mesh.nodes.len() {
        return Err(SoundError::BadReference("a wet face".into()));
    }
    let fluid = Fluid::of(filling, stopped)?;
    let mut both = Both {
        part,
        fluid,
        wet: filling.wet,
        kept: Vec::new(),
    };
    both.keep_volumes()?;
    let pairs = largest_pairs(&both, &[], count, stopped)?;
    let mut out = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let omega2 = 1.0 / pair.theta;
        if !(omega2 > 0.0 && omega2.is_finite()) {
            return Err(SolveError::NotPositiveDefinite.into());
        }
        let (u, p) = pair.vector.split_at(part.size());
        let (mut ku, mut kp) = (vec![0.0; u.len()], vec![0.0; p.len()]);
        part.stiffness(u, &mut ku);
        both.fluid.compression.matvec(p, &mut kp);
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let (own, other) = (dot(u, &ku), dot(p, &kp));
        // The energy must agree with the frequency.
        let remainder = ((own + other) * pair.theta - 1.0).abs();
        if !(remainder <= AGREES) {
            return Err(SolveError::NoConvergence(remainder).into());
        }
        out.push(Common {
            frequency: omega2.sqrt() / TAU,
            displacement: part.expand(u),
            pressure: p.to_vec(),
            in_part: own / (own + other),
            remainder,
        });
    }
    out.sort_by(|a, b| a.frequency.total_cmp(&b.frequency));
    Ok(out)
}

/// How well energy and frequency must agree.
const AGREES: f64 = 1e-3;

impl Both<'_> {
    /// `Lᵀ u`: what the walls do to the fluid.
    fn moved(&self, u: &[f64]) -> Vec<f64> {
        self.wet.moved(&self.part.expand(u))
    }

    /// `L p` on the unknowns of the part.
    fn pushed(&self, p: &[f64]) -> Vec<f64> {
        self.part.gather(&self.wet.pushed(p))
    }

    /// The left matrix solved, without the condition on the volumes.
    fn answer(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        let size = self.part.size();
        let of = |fluid: bool| -> Vec<Vec<f64>> {
            let half = |b: &Vec<f64>| {
                let (u, p) = b.split_at(size);
                let own = if fluid { p } else { u };
                own.to_vec()
            };
            b.iter().map(half).collect()
        };
        let mut out = self.part.solve_all(&of(false))?;
        for (u, p) in out.iter_mut().zip(self.fluid.compress(&of(true))?) {
            u.extend(p);
        }
        Ok(out)
    }

    fn keep_volumes(&mut self) -> Result<(), SolveError> {
        let sides: Vec<Vec<f64>> = (self.fluid.closed.iter())
            .map(|even| {
                let mut c = self.pushed(even);
                let mut p = vec![0.0; even.len()];
                self.fluid.compression.matvec(even, &mut p);
                c.extend(p);
                c
            })
            .collect();
        let answers = self.answer(&sides)?;
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        for (mut c, mut d) in sides.into_iter().zip(answers) {
            for (c0, d0) in &self.kept {
                let by = dot(&c, d0);
                c.iter_mut().zip(c0).for_each(|(c, c0)| *c -= by * c0);
                d.iter_mut().zip(d0).for_each(|(d, d0)| *d -= by * d0);
            }
            let size = dot(&c, &d);
            if !(size > 0.0 && size.is_finite()) {
                return Err(SolveError::NotPositiveDefinite);
            }
            let by = 1.0 / size.sqrt();
            c.iter_mut().chain(&mut d).for_each(|v| *v *= by);
            self.kept.push((c, d));
        }
        Ok(())
    }
}

impl Pencil for Both<'_> {
    fn size(&self) -> usize {
        self.part.size() + self.fluid.size()
    }

    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        Ok(self.solve_all(&[b.to_vec()])?.swap_remove(0))
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        let mut out = self.answer(b)?;
        for x in &mut out {
            for (c, d) in &self.kept {
                let off: f64 = c.iter().zip(&*x).map(|(c, x)| c * x).sum();
                x.iter_mut().zip(d).for_each(|(x, d)| *x -= off * d);
            }
        }
        Ok(out)
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        let size = self.part.size();
        let (u, p) = x.split_at(size);
        let (yu, yp) = y.split_at_mut(size);
        self.part.mass(u, yu);
        let mut moved = vec![0.0; p.len()];
        self.fluid.compression.matvec(p, &mut moved);
        moved
            .iter_mut()
            .zip(self.moved(u))
            .for_each(|(m, w)| *m += w);
        let q = self.fluid.flow(moved);
        let push = self.pushed(&q);
        yu.iter_mut().zip(push).for_each(|(y, f)| *y += f);
        self.fluid.compression.matvec(&q, yp);
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
