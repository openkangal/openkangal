// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a solution on a mesh can be relied on, worked out from its
//! displacements alone (docs/design/solution-quality.md): the estimated
//! error of each element, the jumps of the stress between elements, the
//! energy of the field and the remainder of a mode.

use crate::compute::solve_error;
use crate::frequency::TONNE_PER_MM3;
use crate::own_stress::{own_stresses, FreeStrain};
use crate::refine::error_with;
use crate::rounding::Rounding;
use crate::{AnalysisError, Material, Meshed};
use glam::DVec3;
pub use kangal_fe::error::Cause;
use kangal_field::ElementType;
use std::f64::consts::TAU;

/// A solution judged on its own mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct Judged {
    /// The estimated error, percent of the energy norm.
    pub error: f64,
    /// What each element has of it, percent; the squares add up to its
    /// square.
    pub share: Vec<f64>,
    /// The von Mises stress of each element at the corner where it is
    /// largest, MPa, not averaged with the elements beside it.
    pub stress: Vec<f64>,
    /// The largest jump of the von Mises stress from each element to those
    /// that share a corner with it, MPa.
    pub jump: Vec<f64>,
    /// The strain energy of the field, N·mm.
    pub energy: f64,
    /// It carries no stress: all of the above is 0.
    pub idle: bool,
}

fn never() -> bool {
    false
}

impl Meshed {
    fn check(&self, displacement: &[DVec3]) -> Result<Vec<f64>, AnalysisError> {
        if displacement.len() != self.mesh.nodes.len() {
            return Err(AnalysisError::BadInput("the displacements"));
        }
        Ok(displacement.iter().flat_map(DVec3::to_array).collect())
    }

    /// Judges the solution `displacement` of a body of `material`; `free`:
    /// the strain it takes without stress.
    pub fn judge(
        &self,
        displacement: &[DVec3],
        material: Material,
        free: FreeStrain,
    ) -> Result<Judged, AnalysisError> {
        let flat = self.check(displacement)?;
        let all = own_stresses(&self.mesh, &flat, material, free)?;
        let found = error_with(material, &self.mesh, &flat, &never, free);
        let found = found.ok_or(AnalysisError::BadInput("the mesh"))?;
        let count = self.mesh.element_count();
        let most = match free {
            FreeStrain::Even(e) => e.abs(),
            FreeStrain::AtNodes(all) => kangal_field::largest(all.iter().map(|e| e.abs())),
        };
        if Rounding::of(material, &self.mesh, &flat, most).is_all(&all.stress) {
            let none = vec![0.0; count];
            return Ok(Judged {
                error: 0.0,
                share: none.clone(),
                stress: none.clone(),
                jump: none,
                energy: 0.0,
                idle: true,
            });
        }
        let mut corners: Vec<[f64; 8]> = Vec::with_capacity(count);
        // The smallest and the largest value at every node.
        let mut range = vec![[f64::INFINITY, f64::NEG_INFINITY]; self.mesh.nodes.len()];
        for (e, ty, conn) in self.mesh.elements() {
            let mut own = [0.0; 8];
            let nodes = conn[..ty.corner_count()].iter();
            for (i, (n, v)) in nodes.zip(&mut own).enumerate() {
                *v = kangal_fe::von_mises(&all.stress[all.first[e] + i]);
                let [lo, hi] = &mut range[*n as usize];
                (*lo, *hi) = (lo.min(*v), hi.max(*v));
            }
            corners.push(own);
        }
        let jump = |(e, ty, conn): (usize, ElementType, &[u32])| {
            let at = conn[..ty.corner_count()].iter().zip(&corners[e]);
            at.map(|(n, v)| {
                let [lo, hi] = range[*n as usize];
                (hi - v).max(v - lo)
            })
            .fold(0.0, kangal_field::larger)
        };
        Ok(Judged {
            error: found.percent(),
            share: (0..count).map(|e| found.element_percent(e)).collect(),
            stress: (corners.iter())
                .map(|c| c.iter().copied().fold(0.0, kangal_field::larger))
                .collect(),
            jump: self.mesh.elements().map(jump).collect(),
            energy: found.norm * found.norm / 2.0,
            idle: false,
        })
    }

    /// The mass of `shape` as it moves, for its energy: `u . M u`, in
    /// t mm², for `density` in kg/m³.
    pub fn moving_mass(&self, shape: &[DVec3], density: f64) -> Result<f64, AnalysisError> {
        self.check(shape)?;
        let mut sum = 0.0;
        for (e, _, conn) in self.mesh.elements() {
            let mass = kangal_fe::element_mass(&self.mesh, e).map_err(solve_error)?;
            let own: Vec<DVec3> = conn.iter().map(|n| shape[*n as usize]).collect();
            for (a, u) in own.iter().enumerate() {
                for (b, v) in own.iter().enumerate() {
                    sum += mass[a * own.len() + b] * u.dot(*v);
                }
            }
        }
        Ok(sum * density * TONNE_PER_MM3)
    }

    /// The middle of the corners of an element.
    pub fn middle(&self, element: usize) -> Option<DVec3> {
        let corners = self.corners(element)?;
        Some(corners.iter().sum::<DVec3>() / corners.len() as f64)
    }

    /// The mean length of the edges of an element, mm.
    pub fn size_of(&self, element: usize) -> Option<f64> {
        let edges = self.edges(element)?;
        let sum: f64 = edges.iter().map(|[a, b]| a.distance(*b)).sum();
        Some(sum / edges.len() as f64)
    }
}

/// How far a mode is from being one, as a part: its strain energy against
/// the energy of its movement at `frequency`, Hz. `strain` is
/// [`Judged::energy`] of the shape and `moving` its
/// [`Meshed::moving_mass`], each summed over the bodies.
pub fn mode_remainder(strain: f64, moving: f64, frequency: f64) -> Option<f64> {
    let turning = (TAU * frequency).powi(2);
    let movement = turning * moving / 2.0;
    (strain > 0.0).then(|| (strain - movement).abs() / strain)
}
