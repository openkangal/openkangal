// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free vibration of a model: the equations of its connections hold for the
//! modes as they do for the displacements. Design:
//! `docs/design/mesh-connections.md`, "Modes".

use super::error::CouplingError;
use super::masses::straight;
use super::model::Model;
use super::reduced::Reduced;
use super::solve::ModelOptions;
use super::transform::Transform;
use super::vec3::{cross, sub, V3};
use crate::assembly::Graph;
use crate::geometric::{self, Prestress};
use crate::modal::{participation, size2, square, SHIFT};
use crate::{mass, FeError, Modes, Vibration};
use kangal_field::Mesh;
use kangal_linsolve::{largest_pairs, orthonormal, Analysis, Csr, Pencil, SolveError};

/// Modes take some tens of solutions with one matrix, so a factor pays up to
/// this many times the nodes of a static case, where it may take half of the
/// memory.
const MORE_DIRECT: usize = 4;

/// A small motion of one body as a rigid piece.
#[derive(Clone, Copy, Debug)]
pub struct RigidMotion {
    pub shift: V3,
    pub turn: V3,
    /// The point the turn is about.
    pub about: V3,
}

/// What is asked of [`Model::modes`].
#[derive(Clone, Debug)]
pub struct ModeRequest<'a> {
    /// Of each body, in the mass unit that goes with force and length.
    pub densities: &'a [f64],
    pub count: usize,
    /// The motions nothing holds: for each of them that of every body. They
    /// are left out of the modes.
    pub free: &'a [Vec<RigidMotion>],
    /// The state the bodies vibrate about; where they turn, seen from them and
    /// without the forces of Coriolis.
    pub stress: Option<&'a [Prestress]>,
}

struct Vibrating<'a> {
    solver: &'a Reduced,
    mass: &'a Csr,
    stopped: &'a dyn Fn() -> bool,
}

impl Pencil for Vibrating<'_> {
    fn size(&self) -> usize {
        self.mass.nrows
    }

    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        self.solver.solve(b, self.stopped)
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        self.solver.solve_all(b, self.stopped)
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        self.mass.matvec(x, y);
    }
}

impl Model {
    /// The lowest modes. Loads and enforced displacements do not count, and
    /// faces that can part must not be there. The shapes have three values
    /// for each node, body after body.
    pub fn modes(
        &self,
        request: &ModeRequest,
        options: &ModelOptions,
    ) -> Result<Modes, CouplingError> {
        let sound = |d: &f64| *d > 0.0 && d.is_finite();
        let fits = request.densities.len() == self.bodies.len()
            && request.free.iter().all(|m| m.len() == self.bodies.len())
            && request.stress.is_none_or(|s| s.len() == self.bodies.len());
        if !(fits && request.densities.iter().all(sound) && self.contacts.is_empty()) {
            return Err(CouplingError::BadReference("what the modes need".into()));
        }
        let system = self.assemble_with(options.stopped)?;
        let t = &system.transform;
        let weight = self.per_node(&system.meshes, |b, graph| {
            let density = request.densities[b];
            mass::assemble(&system.meshes[b], density, graph, options.stopped)
        })?;
        let more = self.added_mass()?;
        let total = weight.vals.iter().sum::<f64>() / 3.0 + more.total;
        let weight = match more.is_empty() {
            true => weight,
            false => weight.sum(&more.diagonal(1.0)),
        };
        let mut stiffness = t.reduce_matrix(&system.stiffness);
        if let Some(stress) = request.stress {
            let more = self.per_node(&system.meshes, |b, graph| {
                geometric::assemble(
                    &system.meshes[b],
                    &self.bodies[b].problem.laws(&system.meshes[b])?,
                    &stress[b],
                    graph,
                    options.stopped,
                )
            })?;
            stiffness = stiffness.sum(&t.reduce_matrix(&more));
            let meshes: Vec<&Mesh> = system.meshes.iter().collect();
            let turned = self.softening(&meshes, request.densities, stress, options.stopped)?;
            if let Some(turned) = turned {
                stiffness = stiffness.sum(&t.reduce_matrix(&turned));
            }
        }
        let reduced = t.reduce_matrix(&weight);
        let nodes: Vec<V3> = system.meshes.iter().flat_map(|m| m.nodes.clone()).collect();
        let unit = self.unit(request.densities, &nodes);
        let shift = if request.free.is_empty() {
            0.0
        } else {
            SHIFT * unit
        };
        let shifted = stiffness.sum(&scaled(&reduced, shift));
        let direct = ModelOptions {
            direct_nodes: options.direct_nodes.saturating_mul(MORE_DIRECT),
            ..*options
        };
        let memory = if system.layout.nodes() > options.direct_nodes {
            options.memory / 2
        } else {
            options.memory
        };
        let solver = Reduced::new(&shifted, &system, &direct, || {
            let analysis = Analysis::of(&shifted)?;
            if analysis.bytes() > memory {
                return Err(SolveError::TooLarge(analysis.bytes()).into());
            }
            Ok(analysis.factor(&shifted, options.stopped)?)
        })?;
        let pencil = Vibrating {
            solver: &solver,
            mass: &reduced,
            stopped: options.stopped,
        };
        let motions = request.free.iter().map(|m| self.rigid(m, t));
        let known = orthonormal(&pencil, motions.collect());
        let pairs = largest_pairs(&pencil, &known, request.count, options.stopped)?;

        let (mut work, mut momentum) = (vec![0.0; t.free.len()], vec![0.0; weight.nrows]);
        let mut modes = Vec::with_capacity(pairs.len());
        for pair in pairs {
            shifted.matvec(&pair.vector, &mut work);
            let energy = pair.vector.iter().zip(&work).map(|(x, y)| x * y).sum();
            let omega2 = square(pair.theta, energy, shift, unit)?;
            let mut shape = t.expand_change(&pair.vector);
            weight.matvec(&shape, &mut momentum);
            shape.truncate(3 * nodes.len());
            modes.push(Vibration {
                omega2,
                shape,
                participation: participation(&straight(&momentum, nodes.len()), total),
            });
        }
        modes.sort_by(|a, b| a.omega2.total_cmp(&b.omega2));
        Ok(Modes {
            free: request.free.len(),
            mass: total,
            modes,
        })
    }

    /// A matrix with one number per pair of nodes of each body, the same in
    /// all three directions, over all freedoms.
    pub(super) fn per_node(
        &self,
        meshes: &[kangal_field::Mesh],
        of_body: impl Fn(usize, &Graph) -> Result<Csr, FeError>,
    ) -> Result<Csr, CouplingError> {
        let size = 3 * meshes.iter().map(|m| m.nodes.len()).sum::<usize>() + 6 * self.points.len();
        let mut out = Csr {
            nrows: size,
            ncols: size,
            indptr: vec![0],
            indices: Vec::new(),
            vals: Vec::new(),
        };
        for (b, mesh) in meshes.iter().enumerate() {
            let refuse = |error| match error {
                FeError::Solve(e) => CouplingError::Solve(e),
                error => CouplingError::Engine {
                    body: self.bodies[b].name.clone(),
                    error,
                },
            };
            let own = of_body(b, &Graph::of(mesh).map_err(refuse)?).map_err(refuse)?;
            let first = (out.indptr.len() - 1) as u32;
            for r in 0..own.nrows {
                for i in 0..3 {
                    for k in own.indptr[r]..own.indptr[r + 1] {
                        out.indices.push(first + 3 * own.indices[k] + i);
                        out.vals.push(own.vals[k]);
                    }
                    out.indptr.push(out.indices.len());
                }
            }
        }
        out.indptr.resize(size + 1, out.indices.len());
        Ok(out)
    }

    /// The square of the speed of sound over the size of the whole, by the
    /// softest and the heaviest body.
    fn unit(&self, densities: &[f64], nodes: &[V3]) -> f64 {
        let young = self.bodies.iter().map(|b| b.problem.material.e);
        let heaviest = densities.iter().copied().fold(0.0, f64::max);
        young.fold(f64::MAX, f64::min) / heaviest / size2(nodes)
    }

    /// The unknowns of a motion of rigid bodies. A point goes with the face it
    /// is linked to.
    pub(super) fn rigid(&self, motion: &[RigidMotion], t: &Transform) -> Vec<f64> {
        let mut u = Vec::with_capacity(t.constants().len());
        for (body, m) in self.bodies.iter().zip(motion) {
            for p in &body.mesh.nodes {
                let turned = cross(m.turn, sub(*p, m.about));
                u.extend([0, 1, 2].map(|k| m.shift[k] + turned[k]));
            }
        }
        let points = u.len();
        u.resize(t.constants().len(), 0.0);
        for link in &self.links {
            let (Some(p), Some(m)) = (self.points.get(link.point), motion.get(link.face.body))
            else {
                continue;
            };
            let turned = cross(m.turn, sub(p.place, m.about));
            let own = &mut u[points + 6 * link.point..][..6];
            for k in 0..3 {
                own[k] = m.shift[k] + turned[k];
                own[3 + k] = m.turn[k];
            }
        }
        t.free.iter().map(|&i| u[i]).collect()
    }
}

fn scaled(a: &Csr, factor: f64) -> Csr {
    let mut out = a.clone();
    out.vals.iter_mut().for_each(|v| *v *= factor);
    out
}
