// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a pressure adds to the stiffness because it stays square to its face
//! while the face turns (docs/design/loaded-states.md, "Pressure that turns
//! with its face").
//!
//! With `g1`, `g2` the ways of the face along its local coordinates the force
//! at a point is `-p (g1 x g2)`. A motion `v` of node `c` changes it, and the
//! stiffness is minus that:
//! `K(a, c) v = p sum_w N_a (dN_c/dr (v x g2) + dN_c/ds (g1 x v))`.
//!
//! Over a closed face, or one whose rim is held, the sum is symmetric. What is
//! not belongs to an open rim: the load then has no potential, and the
//! symmetric half alone is used and the rest told ([`super::Buckling`]).

use super::LoadedError;
use crate::conditions::quadrature::FaceNodes;
use crate::conditions::vector::{cross, scale};
use crate::conditions::{ConditionError, Side};
use crate::FeError;
use kangal_field::Mesh;
use kangal_linsolve::{BlockCsr, Coo, Csr};

/// A pressure that stays square to its faces.
#[derive(Clone, Copy, Debug)]
pub struct Following<'a> {
    /// The body its faces are of; not looked at on the sector of a wheel.
    pub body: usize,
    pub faces: &'a [Side],
    /// MPa, positive into the material.
    pub pressure: f64,
}

/// The stiffness of `pressure` on one side of an element between its nodes:
/// their numbers, and the matrix row after row, three freedoms for each node.
/// Its symmetric half is what a load with a potential adds.
pub fn turned_side(
    mesh: &Mesh,
    side: Side,
    pressure: f64,
) -> Result<(Vec<u32>, Vec<f64>), LoadedError> {
    let face = FaceNodes::new(mesh, side).map_err(of_condition)?;
    let ids = face.ids().to_vec();
    let n = 3 * ids.len();
    let mut out = vec![0.0; n * n];
    face.visit(|p, w| {
        let [g1, g2] = p.along;
        for k in 0..3 {
            let mut e = [0.0; 3];
            e[k] = 1.0;
            // The change of the area for a motion along `k`.
            let by = [cross(e, g2), cross(g1, e)];
            for a in 0..ids.len() {
                let share = w * pressure * p.n[a];
                for c in 0..ids.len() {
                    let [r, s] = p.dn[c];
                    let force = [scale(by[0], share * r), scale(by[1], share * s)];
                    for i in 0..3 {
                        out[(3 * a + i) * n + 3 * c + k] += force[0][i] + force[1][i];
                    }
                }
            }
        }
    });
    Ok((ids, out))
}

/// That of all pressures on the nodes of one body.
fn of_body<'a>(
    mesh: &Mesh,
    all: impl Iterator<Item = &'a Following<'a>>,
) -> Result<Csr, LoadedError> {
    let size = 3 * mesh.nodes.len();
    let mut out = Coo::new(size, size);
    for f in all {
        if !f.pressure.is_finite() {
            return Err(LoadedError::BadInput("a pressure"));
        }
        for &side in f.faces {
            let (ids, own) = turned_side(mesh, side, f.pressure)?;
            let at = |n: usize| 3 * ids[n / 3] as usize + n % 3;
            for (r, row) in own.chunks_exact(3 * ids.len()).enumerate() {
                for (c, v) in row.iter().enumerate() {
                    out.push(at(r), at(c), *v);
                }
            }
        }
    }
    Ok(out.to_csr())
}

/// The matrix over all freedoms of the bodies.
pub(super) struct Turning {
    own: Vec<Csr>,
    /// Which of `own` is that of each body.
    of: Vec<usize>,
}

impl Turning {
    /// Of `copies` bodies with the same mesh.
    pub(super) fn of(
        mesh: &Mesh,
        copies: usize,
        all: &[Following],
    ) -> Result<Turning, LoadedError> {
        Ok(Turning {
            own: vec![of_body(mesh, all.iter())?],
            of: vec![0; copies],
        })
    }

    /// Of bodies with their own pressures.
    pub(super) fn of_bodies(meshes: &[&Mesh], all: &[Following]) -> Result<Turning, LoadedError> {
        if all.iter().any(|f| f.body >= meshes.len()) {
            return Err(LoadedError::BadInput("the body of a pressure"));
        }
        let of = |(b, mesh): (usize, &&Mesh)| of_body(mesh, all.iter().filter(|f| f.body == b));
        Ok(Turning {
            own: (meshes.iter().enumerate())
                .map(of)
                .collect::<Result<_, _>>()?,
            of: (0..meshes.len()).collect(),
        })
    }

    /// Adds the symmetric half for body `b` to blocks between its nodes.
    pub(super) fn add_blocks(&self, b: usize, to: &mut BlockCsr) {
        let own = &self.own[self.of[b]];
        let mut add = |r: usize, c: usize, v: f64| {
            if let Some(at) = to.position(r / 3, c / 3) {
                to.vals[at][3 * (r % 3) + c % 3] += 0.5 * v;
            }
        };
        for r in 0..own.nrows {
            for at in own.indptr[r]..own.indptr[r + 1] {
                let c = own.indices[at] as usize;
                add(r, c, own.vals[at]);
                add(c, r, own.vals[at]);
            }
        }
    }

    /// `K x` and `Kᵀ x`; what comes after the nodes stays zero.
    fn both(&self, x: &[f64]) -> [Vec<f64>; 2] {
        let mut out = [vec![0.0; x.len()], vec![0.0; x.len()]];
        let mut first = 0;
        for own in self.of.iter().map(|n| &self.own[*n]) {
            for r in 0..own.nrows {
                for at in own.indptr[r]..own.indptr[r + 1] {
                    let (c, v) = (own.indices[at] as usize, own.vals[at]);
                    out[0][first + r] += v * x[first + c];
                    out[1][first + c] += v * x[first + r];
                }
            }
            first += own.nrows;
        }
        out
    }

    /// Adds the symmetric half times `x` to `y`.
    pub(super) fn add(&self, x: &[f64], y: &mut [f64]) {
        let [own, across] = self.both(x);
        for (y, (a, b)) in y.iter_mut().zip(own.iter().zip(&across)) {
            *y += 0.5 * (a + b);
        }
    }

    /// Adds the half that is left out, times `x` and `factor`, to `y`.
    pub(super) fn add_left_out(&self, x: &[f64], factor: f64, y: &mut [f64]) {
        let [own, across] = self.both(x);
        for (y, (a, b)) in y.iter_mut().zip(own.iter().zip(&across)) {
            *y += 0.5 * factor * (a - b);
        }
    }

    /// The other half over the whole, seen by the free motions: `expand` and
    /// `gather` are those of the held structure with `size` unknowns.
    pub(super) fn one_sided(
        &self,
        size: usize,
        expand: impl Fn(&[f64]) -> Vec<f64>,
        gather: impl Fn(&[f64]) -> Vec<f64>,
    ) -> f64 {
        // Any motion with nothing special about it.
        let any: Vec<f64> = (0..size).map(|i| (1.3 * i as f64 + 0.7).sin()).collect();
        let [own, across] = self.both(&expand(&any)).map(|v| gather(&v));
        let whole: f64 = own.iter().map(|x| x * x).sum();
        let off: f64 = own.iter().zip(&across).map(|(a, b)| (a - b).powi(2)).sum();
        match whole > 0.0 {
            true => 0.5 * (off / whole).sqrt(),
            false => 0.0,
        }
    }
}

fn of_condition(e: ConditionError) -> LoadedError {
    match e {
        ConditionError::Fe(e) => LoadedError::Fe(e),
        _ => LoadedError::Fe(FeError::BadReference),
    }
}

#[cfg(test)]
#[path = "following_tests.rs"]
mod tests;
