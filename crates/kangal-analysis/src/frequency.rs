// SPDX-License-Identifier: AGPL-3.0-or-later
//! Natural frequencies of a solid (docs/design/analysis-document.md,
//! "Frequency case"): the lowest modes of the free vibration, held by
//! restraints or free in space.

use crate::compute::{
    check_holds, check_material, check_mesh, positive, solve_error, solve_options, start, unloaded,
    vectors,
};
use crate::skin::skin;
use crate::supports::hold;
use crate::{AnalysisError, Material, MeshSpec, Meshed, Restraint, Stage, Watch};
use glam::DVec3;
use kangal_geom::brep::Solid;
use std::f64::consts::TAU;

/// The natural frequencies of a solid.
#[derive(Clone, Debug)]
pub struct FrequencyCase<'a> {
    pub solid: &'a Solid,
    pub material: Material,
    /// kg/m³.
    pub density: f64,
    pub mesh: MeshSpec,
    /// Empty: a free part. Its rigid motions are left out of the modes.
    pub restraints: Vec<Restraint>,
    /// How many modes, the lowest ones.
    pub modes: usize,
}

/// A way the part vibrates.
#[derive(Clone, Debug)]
pub struct Mode {
    /// Hz.
    pub frequency: f64,
    /// The displacement of each node, its largest length 1.
    pub shape: Vec<DVec3>,
    /// The part of the mass that moves along X, Y and Z, 0 to 1.
    pub participation: [f64; 3],
}

/// What a frequency case gives.
#[derive(Clone, Debug)]
pub struct FrequencyResult {
    pub nodes: Vec<DVec3>,
    /// As in [`crate::StaticResult`].
    pub skin: Vec<[u32; 3]>,
    pub elements: usize,
    /// kg.
    pub mass: f64,
    /// By rising frequency.
    pub modes: Vec<Mode>,
    /// The motions as a whole that nothing holds; they are not among the modes.
    pub free: usize,
}

/// The largest number of modes of one case.
pub const MAX_MODES: usize = 100;

/// kg/m³ to t/mm³, the unit that goes with N and mm: 1 N = 1 t mm/s².
pub const TONNE_PER_MM3: f64 = 1e-12;

/// Computes `case` on the mesh made of its solid with its mesh settings.
///
/// Motions the restraints leave to the part as a whole, all six without any,
/// have no frequency: they are left out and counted. The only stage is [`Stage::Solve`].
pub fn compute_frequency(
    meshed: &Meshed,
    case: &FrequencyCase,
    watch: &mut Watch,
) -> Result<FrequencyResult, AnalysisError> {
    check(case)?;
    start(watch, Stage::Solve)?;
    let mesh: &kangal_field::Mesh = &meshed.mesh;
    let mut problem = unloaded(case.material);
    hold(case.solid, &case.restraints, mesh, &mut problem).map_err(solve_error)?;
    let out = kangal_fe::modes(
        mesh,
        &problem,
        case.density * TONNE_PER_MM3,
        case.modes,
        &solve_options(&watch.stopped),
    )
    .map_err(solve_error)?;

    let modes: Vec<Mode> = out.modes.iter().map(mode).collect();
    let good = |m: &Mode| m.frequency.is_finite() && m.shape.iter().all(|d| d.is_finite());
    if !modes.iter().all(good) {
        return Err(AnalysisError::Solve("the result is not finite".into()));
    }
    Ok(FrequencyResult {
        nodes: mesh.nodes.iter().copied().map(DVec3::from).collect(),
        skin: skin(mesh),
        elements: mesh.element_count(),
        mass: 1000.0 * out.mass,
        modes,
        free: out.free,
    })
}

impl FrequencyResult {
    /// What is to be said of the motions that are left out.
    pub fn note_of_free(&self) -> Option<String> {
        let ways = match self.free {
            0 => return None,
            1 => "one way".to_owned(),
            n => format!("{n} ways"),
        };
        Some(format!(
            "Nothing keeps the part from moving as a whole in {ways}. Such a motion has no \
             frequency (0 Hz) and is not listed: the modes are those beside it"
        ))
    }
}

/// What can be refused without a mesh.
pub(crate) fn check(case: &FrequencyCase) -> Result<(), AnalysisError> {
    check_material(case.material)?;
    if !positive(case.density) {
        return Err(AnalysisError::BadInput("the density"));
    }
    if !(1..=MAX_MODES).contains(&case.modes) {
        return Err(AnalysisError::BadInput("the number of modes"));
    }
    check_mesh(case.solid, &case.mesh)?;
    if !case.restraints.is_empty() {
        check_holds(case.solid, &case.restraints)?;
    }
    Ok(())
}

pub(crate) fn mode(v: &kangal_fe::Vibration) -> Mode {
    let mut shape = vectors(&v.shape);
    let largest = shape.iter().map(|d| d.length()).fold(0.0, f64::max);
    for d in &mut shape {
        *d /= largest;
    }
    Mode {
        frequency: v.omega2.sqrt() / TAU,
        shape,
        participation: v.participation,
    }
}
