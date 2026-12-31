// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of motion of joined bodies with their dampers, whole: for
//! damping that ties the natural motions to each other
//! (`docs/design/response-by-modes.md`, "By the full equations").
//!
//! The stiffness keeps its parts apart, since each may lose energy in its own
//! measure: one of every group of bodies, one of the joints, one of the stress
//! the structure stands under, which loses nothing.

use super::assembled::side_by_side;
use super::basis::as_one;
use super::parts::{Added, PerPair, EVEN};
use super::{LoadedError, Prestress, Subject};
use crate::assembly::{stiffness, Graph};
use crate::coupling::{Model, Transform};
use crate::system::SolveOptions;
use kangal_linsolve::quadratic::{
    motions_between, told, DampedMotion, Equations, Pull, Quadratic, Small,
};
use kangal_linsolve::{c64, BlockCsr, Csr, SolveError};
use std::collections::BTreeMap;

/// What a stiffness counts while it swings, as times what it is at rest: the
/// part that gives its energy back, and the part that loses it, a quarter of a
/// turn ahead. `[1, 2 z]`: the share `z` of the critical damping.
pub type Stiff = [f64; 2];

/// What goes into the equations beside the bodies and their joints.
pub struct FullRequest<'a> {
    /// t/mm³, of every body.
    pub densities: &'a [f64],
    /// As in [`super::LoadedRequest`].
    pub stress: Option<&'a [Prestress]>,
    /// The group of every body; groups are counted from 0 on.
    pub groups: &'a [usize],
    /// Of every damper the force for each speed, N s/mm, and how far its ends
    /// move apart by each number of the motion of the nodes
    /// ([`Model::joint_pulls`]).
    pub dampers: &'a [(f64, Vec<f64>)],
}

/// Mass, damping and stiffness over the unknowns.
pub struct FullEquations {
    quadratic: Quadratic,
    transform: Transform,
    mass: PerPair,
    /// Of all bodies.
    nodes: usize,
    freedoms: usize,
    groups: usize,
    stands: bool,
}

/// What a force that swings does at many frequencies.
pub struct FullAnswer {
    /// Three numbers per node each, body after body.
    pub patterns: Vec<Vec<f64>>,
    /// For each frequency how much of each pattern is in the answer.
    pub weights: Vec<Vec<c64>>,
    /// Full solutions that were made.
    pub solutions: usize,
    /// The most that was left of the force where it was looked at.
    pub remainder: f64,
}

/// The bodies with a number from `of` along the diagonal, the others empty.
fn only(bodies: &[BlockCsr], of: impl Fn(usize) -> bool, size: usize) -> Csr {
    let empty = |b: &BlockCsr| BlockCsr::zero(vec![0; b.rows() + 1], Vec::new());
    let own: Vec<BlockCsr> = (bodies.iter().enumerate())
        .filter(|(b, _)| !of(*b))
        .map(|(_, k)| empty(k))
        .collect();
    let mut without = own.iter();
    let all = bodies.iter().enumerate().filter_map(|(b, k)| match of(b) {
        true => Some(k),
        false => without.next(),
    });
    side_by_side(all, size)
}

fn negative(mut a: Csr) -> Csr {
    a.vals.iter_mut().for_each(|v| *v = -*v);
    a
}

impl FullEquations {
    /// `model` has no joint that can open.
    pub fn new(
        model: &Model,
        request: &FullRequest,
        options: &SolveOptions,
    ) -> Result<FullEquations, LoadedError> {
        let subject = Subject::Joined(model);
        subject.check()?;
        let stopped = options.stopped;
        let bodies = model.bodies.len();
        let groups = request.groups.iter().max().map_or(0, |g| g + 1);
        if request.groups.len() != bodies || groups > bodies {
            return Err(LoadedError::BadInput("the groups of the bodies"));
        }
        let mass = PerPair::mass_of(&subject, request.densities, stopped)?;
        let system = model.assemble_with(stopped)?;
        let nodes: usize = system.meshes.iter().map(|m| m.nodes.len()).sum();
        let (size, transform) = (system.stiffness.nrows, system.transform);

        let mut own = Vec::with_capacity(bodies);
        for (body, mesh) in model.bodies.iter().zip(&system.meshes) {
            let (laws, graph) = (body.problem.laws(mesh)?, Graph::of(mesh)?);
            own.push(stiffness(mesh, &laws, &BTreeMap::new(), &graph, stopped)?);
        }
        let mut parts: Vec<Csr> = (0..groups)
            .map(|g| transform.reduce_matrix(&only(&own, |b| request.groups[b] == g, size)))
            .collect();
        // All that is not in a body: springs, bolts, joints.
        let rest = system.stiffness.sum(&negative(only(&own, |_| true, size)));
        parts.push(transform.reduce_matrix(&rest));
        drop(own);
        if let Some(state) = request.stress {
            let stress = PerPair::stress(&subject.meshes(), &subject.laws()?, state, stopped)?;
            let stress = spread(&stress, bodies, size);
            let meshes = subject.meshes();
            let turned = model.softening(&meshes, request.densities, state, stopped)?;
            let stress = match turned {
                Some(turned) => stress.sum(&turned),
                None => stress,
            };
            parts.push(transform.reduce_matrix(&stress));
        }
        let weighs = transform.reduce_matrix(&spread(&mass, bodies, size));
        let pull = |(coefficient, along): &(f64, Vec<f64>)| {
            if along.len() != 3 * nodes {
                return Err(LoadedError::BadInput("the ends of a damper"));
            }
            let mut all = along.clone();
            all.resize(size, 0.0);
            Ok(Pull {
                size: *coefficient,
                along: transform.gather(&all),
            })
        };
        let pulls = (request.dampers.iter().map(pull)).collect::<Result<Vec<_>, _>>()?;
        let parts: Vec<&Csr> = parts.iter().collect();
        let quadratic = Quadratic::new(&weighs, None, &parts, pulls)?;
        if quadratic.bytes() > options.memory {
            return Err(SolveError::TooLarge(quadratic.bytes()).into());
        }
        Ok(FullEquations {
            quadratic,
            transform,
            mass,
            nodes,
            freedoms: size,
            groups,
            stands: request.stress.is_some(),
        })
    }

    /// `own + i lost` of each group, and of the joints last.
    fn factors(&self, stiff: &[Stiff]) -> Result<Vec<c64>, LoadedError> {
        let fine =
            |[own, lost]: &Stiff| *own > 0.0 && own.is_finite() && *lost >= 0.0 && lost.is_finite();
        if stiff.len() != self.groups + 1 || !stiff.iter().all(fine) {
            return Err(LoadedError::BadInput("the damping of the bodies"));
        }
        let mut out: Vec<c64> = stiff.iter().map(|[a, b]| c64::new(*a, *b)).collect();
        if self.stands {
            out.push(c64::new(1.0, 0.0));
        }
        Ok(out)
    }

    /// Forces on the nodes, three for each, as forces on the unknowns.
    pub fn forces(&self, on_nodes: &[f64]) -> Result<Vec<f64>, LoadedError> {
        if on_nodes.len() != 3 * self.nodes {
            return Err(LoadedError::BadInput("the forces on the nodes"));
        }
        let mut all = on_nodes.to_vec();
        all.resize(self.freedoms, 0.0);
        Ok(self.transform.gather(&all))
    }

    /// The forces of the inertia, seen from what holds the structure, while
    /// that is accelerated by `a`.
    pub fn inertia(&self, a: [f64; 3]) -> Vec<f64> {
        let mut f = vec![0.0; self.freedoms];
        self.mass
            .apply(&as_one(a, self.nodes, self.freedoms), &mut f);
        f.iter_mut().for_each(|f| *f = -*f);
        self.transform.gather(&f)
    }

    /// The answer to `force`, over the unknowns, at `places`: rad/s, rising,
    /// with how stiff each group and the joints are there.
    pub fn answer(
        &self,
        force: &[f64],
        places: &[(f64, Vec<Stiff>)],
        stopped: &dyn Fn() -> bool,
    ) -> Result<FullAnswer, LoadedError> {
        let places = (places.iter())
            .map(|(omega, stiff)| Ok((*omega, self.factors(stiff)?)))
            .collect::<Result<Vec<_>, LoadedError>>()?;
        let small: Small = self.quadratic.small(&places, force, stopped)?;
        let expand = |v: &Vec<f64>| {
            let mut u = self.transform.expand_change(v);
            u.truncate(3 * self.nodes);
            u
        };
        let weights = places.iter().map(|(omega, k)| small.answer(*omega, k));
        Ok(FullAnswer {
            patterns: small.vectors.iter().map(expand).collect(),
            weights: weights.collect::<Result<_, _>>()?,
            solutions: small.solutions,
            remainder: small.remainder,
        })
    }

    /// The motions with their damping between `range`, rad/s, at most about
    /// `most` of them, as a person reads them; `false`: there may be more.
    pub fn motions(
        &self,
        stiff: &[Stiff],
        range: [f64; 2],
        most: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(Vec<DampedMotion>, bool), LoadedError> {
        let equations: Equations = self.quadratic.with(&self.factors(stiff)?)?;
        let (all, complete) = motions_between(&equations, range, most, stopped)?;
        Ok((told(all, equations.is_real()), complete))
    }
}

/// A matrix with one number per pair of nodes over all freedoms.
pub(super) fn spread(own: &PerPair, bodies: usize, size: usize) -> Csr {
    let mut added = Added::default();
    added.push(own, EVEN);
    let each: Vec<BlockCsr> = (0..bodies).filter_map(|b| added.of_body(b)).collect();
    let all = side_by_side(&each, size);
    match added.beside() {
        Some(more) => all.sum(&more),
        None => all,
    }
}

#[cfg(test)]
#[path = "full_tests.rs"]
mod tests;
