// SPDX-License-Identifier: AGPL-3.0-or-later
//! How wrong a solution is, and meshes made finer where it is wrong until
//! it is good enough (docs/design/analysis-options.md, "Refinement"). The
//! estimate and the sizes come from `kangal-fe` (docs/design/
//! error-estimate.md).

use crate::compute::compute_on;
use crate::finer::{compute_finer, Ending, Followed, Judged, ToMesh};
use crate::loads::free_strain;
use crate::own_stress::{own_stresses, FreeStrain};
use crate::{
    AnalysisError, Load, Material, MeshSpec, Meshed, Stage, StaticCase, StaticResult, Watch,
};
use kangal_fe::error::{
    estimate, estimate_averaged, gradient_flux, stress_energy, ErrorEstimate, Sample, SizeLimits,
    SizePlan, SizeSource,
};
use kangal_field::Mesh;
use kangal_volmesh::SizePoint;

/// When the refinement ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Refine {
    /// The estimated error to reach, percent of the energy norm.
    pub target: f64,
    /// The most meshes, the first one included.
    pub passes: usize,
    /// The values followed may still change by so much from one mesh to the
    /// next, percent; `None`: they are not looked at.
    pub settles: Option<f64>,
    /// Of a study with stresses: the largest stress is followed, not the
    /// largest displacement.
    pub by_stress: bool,
    /// No mesh with more nodes, all bodies together, is computed.
    pub most_nodes: Option<usize>,
    /// Elements may become so many times as large as the mesh asks for where
    /// nothing happens; `None`: never larger.
    pub coarser: Option<f64>,
}

impl Refine {
    /// The first mesh and no other.
    pub(crate) const ONCE: Refine = Refine {
        target: 5.0,
        passes: 1,
        settles: None,
        by_stress: false,
        most_nodes: None,
        coarser: None,
    };
}

impl Default for Refine {
    fn default() -> Refine {
        Refine {
            target: 5.0,
            passes: 4,
            settles: None,
            by_stress: false,
            most_nodes: None,
            coarser: None,
        }
    }
}

/// A static case on its last mesh.
#[derive(Clone, Debug)]
pub struct Refined {
    pub result: StaticResult,
    /// Each mesh with what it gave.
    pub passes: Vec<Pass>,
    /// The last mesh when there was more than one.
    pub mesh: Option<Meshed>,
    pub ending: Ending,
}

/// What one mesh gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pass {
    pub nodes: usize,
    pub elements: usize,
    /// Percent of the energy norm; `None` when it could not be estimated.
    pub error: Option<f64>,
    pub max_displacement: f64,
    pub max_von_mises: f64,
}

/// The estimated error of the displacements `u` of a body under `loads`.
pub(crate) fn error_of(
    material: Material,
    loads: &[Load],
    mesh: &Mesh,
    u: &[f64],
    stopped: &dyn Fn() -> bool,
) -> Option<ErrorEstimate> {
    let free = FreeStrain::Even(free_strain(loads));
    error_with(material, mesh, u, stopped, free)
}

/// The same for a body that wants to take the strain `free`.
pub(crate) fn error_with(
    material: Material,
    mesh: &Mesh,
    u: &[f64],
    stopped: &dyn Fn() -> bool,
    free: FreeStrain,
) -> Option<ErrorEstimate> {
    if !in_tets(mesh) {
        let Material { young, poisson } = material;
        let own = own_stresses(mesh, u, material, free).ok()?;
        let energy = |s: &[f64; 6]| stress_energy(young, poisson, s);
        return estimate_averaged(mesh, &own.first, &own.stress, energy, stopped).ok();
    }
    error_by(material, mesh, u, stopped, |s| {
        let (g, free) = (s.gradient, free.at(s));
        [
            g[0][0] - free,
            g[1][1] - free,
            g[2][2] - free,
            g[1][2] + g[2][1],
            g[0][2] + g[2][0],
            g[0][1] + g[1][0],
        ]
    })
}

pub(crate) fn in_tets(mesh: &Mesh) -> bool {
    mesh.blocks.iter().all(|b| b.ty.is_tet())
}

/// The same with the strain that `strain` makes of the motion at a point, in
/// the order `11 22 33 23 13 12`; `None` for elements that are no tetrahedra.
pub(crate) fn error_by(
    material: Material,
    mesh: &Mesh,
    u: &[f64],
    stopped: &dyn Fn() -> bool,
    strain: impl Fn(&Sample) -> [f64; 6],
) -> Option<ErrorEstimate> {
    let Material { young, poisson } = material;
    if !in_tets(mesh) {
        return None;
    }
    let d = kangal_fe::Material {
        e: young,
        nu: poisson,
    }
    .d_matrix();
    let flux = gradient_flux(mesh, u, 3, 6, |s, out| {
        let strain = strain(s);
        for (o, row) in out.iter_mut().zip(&d) {
            *o = row.iter().zip(&strain).map(|(d, e)| d * e).sum();
        }
    });
    let energy = |_: usize, s: &[f64]| stress_energy(young, poisson, s);
    let flux = flux.ok()?.shared(mesh.blocks[0].ty, |_| d);
    estimate(mesh, &flux, &[], energy, stopped).ok()
}

/// Computes `case` on `meshed`, then on meshes made finer where the error
/// is large, until `refine` is satisfied. A mesh that would be too large ends
/// the refinement with what there is.
pub fn compute_refined(
    meshed: &Meshed,
    case: &StaticCase,
    refine: Refine,
    watch: &mut Watch,
) -> Result<Refined, AnalysisError> {
    let body = ToMesh {
        solid: case.solid,
        spec: &case.mesh,
    };
    let mut passes = Vec::new();
    let mut run = |on: &[&Meshed], watch: &mut Watch| {
        let result = compute_on(on[0], case, watch)?;
        let u: Vec<f64> = (result.displacement.iter())
            .flat_map(|d| d.to_array())
            .collect();
        let found = error_of(case.material, &case.loads, &on[0].mesh, &u, &watch.stopped);
        passes.push(Pass::of(&result));
        let judged = Judged {
            errors: found.map(|e| vec![e]),
            followed: vec![refine.follows(&result)],
        };
        Ok((result, judged))
    };
    let found = compute_finer(&[body], &[meshed], refine, watch, &mut run)?;
    Ok(Refined {
        result: found.result,
        passes,
        mesh: found.meshes.into_iter().next(),
        ending: found.ending,
    })
}

impl Refine {
    pub(crate) fn check(&self) -> Result<(), AnalysisError> {
        let above = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
        if !(self.target > 0.0 && self.target < 100.0 && self.passes > 0) {
            return Err(AnalysisError::BadInput("the wanted error"));
        }
        if !above(self.settles) {
            return Err(AnalysisError::BadInput(
                "the change that is left from mesh to mesh",
            ));
        }
        match above(self.coarser) {
            true => Ok(()),
            false => Err(AnalysisError::BadInput("the largest elements")),
        }
    }

    /// The value of a study with stresses that has to stand still.
    pub(crate) fn follows(&self, r: &StaticResult) -> Followed {
        Followed::itself(match self.by_stress {
            true => r.max_von_mises.value,
            false => r.max_displacement.value,
        })
    }
}

/// How small and large the settings let an element become.
pub(crate) fn limits_of(spec: &MeshSpec) -> SizeLimits {
    let least = spec.detail.min_size.unwrap_or(spec.size / 32.0);
    let mut limits = SizeLimits::new(least.min(spec.size), spec.size);
    limits.growth = spec.detail.growth.unwrap_or(limits.growth).max(1.01);
    limits
}

/// The sizes of `plan` as the mesher takes them.
pub(crate) fn points_of(plan: &SizePlan) -> Vec<SizePoint> {
    let of = |s: &SizeSource| SizePoint {
        at: s.point.into(),
        radius: s.radius,
        size: s.size,
    };
    plan.sources.iter().map(of).collect()
}

impl Pass {
    pub(crate) fn of(r: &StaticResult) -> Pass {
        Pass {
            nodes: r.nodes.len(),
            elements: r.elements,
            error: r.error,
            max_displacement: r.max_displacement.value,
            max_von_mises: r.max_von_mises.value,
        }
    }
}

/// The stages a refinement can take, for its progress: those of the first
/// mesh, which is made before, are not counted.
pub fn stages(refine: Refine) -> usize {
    let all = Stage::ALL.len();
    refine.passes.max(1) * all - 1
}
