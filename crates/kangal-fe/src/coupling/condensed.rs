// SPDX-License-Identifier: AGPL-3.0-or-later
//! The matrices of a model for work of others: `kangal-condensed` brings a
//! part down to its points with them. Design:
//! `docs/design/condensed-parts.md`, "From a mesh".

use super::error::CouplingError;
use super::modal::RigidMotion;
use super::model::Model;
use super::transform::Transform;
use super::vec3::V3;
use crate::assembly::Graph;
use crate::geometric::{self, Prestress};
use crate::{mass, FeError};
use kangal_field::Mesh;
use kangal_linsolve::Csr;

/// A model without loads, over its unknowns.
#[derive(Clone, Debug)]
pub struct Matrices {
    pub stiffness: Csr,
    pub mass: Csr,
    /// The six freedoms of each point, a row for each.
    pub points: Csr,
    /// The six motions as one piece, in the unknowns: along the axes, then
    /// about them through `about`. Supports do not hold them back.
    pub rigid: Vec<Vec<f64>>,
    pub about: V3,
    /// Of all nodes, body after body.
    pub nodes: Vec<V3>,
    /// All that it weighs.
    pub total: f64,
    /// Over all freedoms, before the equations.
    weight: Csr,
    transform: Transform,
    meshes: Vec<Mesh>,
}

impl Matrices {
    /// The ways of the nodes, three for each, for the unknowns `q`.
    pub fn ways(&self, q: &[f64]) -> Vec<f64> {
        let mut out = self.transform.expand_change(q);
        out.truncate(3 * self.nodes.len());
        out
    }

    /// Forces on the nodes, three for each, as forces on the unknowns.
    pub fn gather(&self, forces: &[f64]) -> Vec<f64> {
        let mut all = forces.to_vec();
        all.resize(self.weight.nrows, 0.0);
        self.transform.gather(&all)
    }

    /// The masses of the nodes times their `ways`.
    pub fn weigh(&self, ways: &[f64]) -> Vec<f64> {
        let mut all = ways.to_vec();
        all.resize(self.weight.nrows, 0.0);
        let mut out = vec![0.0; all.len()];
        self.weight.matvec(&all, &mut out);
        out.truncate(ways.len());
        out
    }
}

impl Model {
    /// Its stiffness and mass with all connections. `densities`: of each
    /// body, as in [`super::ModeRequest`]. Faces that can part must not be
    /// there.
    pub fn matrices(
        &self,
        densities: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Matrices, CouplingError> {
        let sound = |d: &f64| *d > 0.0 && d.is_finite();
        let fits = densities.len() == self.bodies.len() && self.contacts.is_empty();
        if !(fits && densities.iter().all(sound)) {
            return Err(CouplingError::BadReference("what the mass needs".into()));
        }
        let system = self.assemble_with(stopped)?;
        let weight = self.per_node(&system.meshes, |b, graph| {
            mass::assemble(&system.meshes[b], densities[b], graph, stopped)
        })?;
        let more = self.added_mass()?;
        let total = weight.vals.iter().sum::<f64>() / 3.0 + more.total;
        let weight = match more.is_empty() {
            true => weight,
            false => weight.sum(&more.diagonal(1.0)),
        };
        let t = &system.transform;
        let nodes: Vec<V3> = system.meshes.iter().flat_map(|m| m.nodes.clone()).collect();
        let mut about = [0.0; 3];
        for p in &nodes {
            (0..3).for_each(|k| about[k] += p[k] / nodes.len() as f64);
        }
        let rigid = (0..6).map(|k| {
            let unit = |first: usize| [0, 1, 2].map(|i| f64::from(u8::from(first + i == k)));
            let motion = RigidMotion {
                shift: unit(0),
                turn: unit(3),
                about,
            };
            self.rigid(&vec![motion; self.bodies.len()], t)
        });
        Ok(Matrices {
            stiffness: t.reduce_matrix(&system.stiffness),
            mass: t.reduce_matrix(&weight),
            points: last_rows(t.matrix(), 3 * nodes.len()),
            rigid: rigid.collect(),
            about,
            total,
            weight,
            transform: system.transform.clone(),
            nodes,
            meshes: system.meshes,
        })
    }

    /// How much stiffer the stress of the rest state `rest` (the ways of all
    /// nodes) makes the model between each two of `ways`, row by row.
    pub fn pulled(
        &self,
        of: &Matrices,
        rest: &[f64],
        ways: &[Vec<f64>],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<f64>, CouplingError> {
        let count = ways.len();
        let mut out = vec![0.0; count * count];
        let mut first = 0;
        for (body, mesh) in self.bodies.iter().zip(&of.meshes) {
            let refuse = |error| match error {
                FeError::Solve(e) => CouplingError::Solve(e),
                error => CouplingError::Engine {
                    body: body.name.clone(),
                    error,
                },
            };
            let own = first..first + 3 * mesh.nodes.len();
            first = own.end;
            let state = Prestress {
                displacement: rest[own.clone()].to_vec(),
                ..Prestress::default()
            };
            let laws = body.problem.laws(mesh).map_err(refuse)?;
            let graph = Graph::of(mesh).map_err(refuse)?;
            let g = geometric::assemble(mesh, &laws, &state, &graph, stopped).map_err(refuse)?;
            // The three directions do not mix.
            for k in 0..3 {
                let along = |w: &Vec<f64>| -> Vec<f64> {
                    w[own.clone()].iter().skip(k).step_by(3).copied().collect()
                };
                let all: Vec<Vec<f64>> = ways.iter().map(along).collect();
                let mut felt = vec![0.0; mesh.nodes.len()];
                for (j, w) in all.iter().enumerate() {
                    g.matvec(w, &mut felt);
                    for (i, other) in all.iter().enumerate() {
                        let sum: f64 = other.iter().zip(&felt).map(|(a, b)| a * b).sum();
                        out[i * count + j] += sum;
                    }
                }
            }
        }
        Ok(out)
    }
}

/// The rows of `a` from `first` on.
fn last_rows(a: &Csr, first: usize) -> Csr {
    let start = a.indptr[first];
    Csr {
        nrows: a.nrows - first,
        ncols: a.ncols,
        indptr: a.indptr[first..].iter().map(|p| p - start).collect(),
        indices: a.indices[start..].to_vec(),
        vals: a.vals[start..].to_vec(),
    }
}
