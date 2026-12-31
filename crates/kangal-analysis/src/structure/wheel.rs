// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bladed wheel computed on one of its sectors: stress while it turns, and
//! its modes by nodal diameters (docs/design/loaded-states.md, "Wheels").

use super::by_place::laws;
use super::check::{check, check_loads, density, refuse};
use super::linear::{loaded_error, options, Shape};
use super::loads::body_loads;
use super::masses::refuse_any;
use super::one_body::{is_one, restraints};
use super::{turns, BodyFace, Load, Structure};
use crate::compute::{solve_error, start, unloaded, vectors};
use crate::frequency::TONNE_PER_MM3;
use crate::supports::{bed, hold, need_conditions, set};
use crate::{AnalysisError, Hold, Meshed, Restraint, Stage, Watch, MAX_MODES};
use glam::DVec3;
use kangal_fe::conditions::{Axis, Springs};
use kangal_fe::loaded::{self as engine, WheelRequest};
use kangal_fe::{Prestress, Problem};
use kangal_field::Mesh;
use std::f64::consts::TAU;

/// How a structure of one body, a sector, makes a wheel. Its restraints and
/// loads are those of every sector.
#[derive(Clone, Debug, PartialEq)]
pub struct WheelPlan {
    pub point: DVec3,
    /// Of the turning, right-handed.
    pub direction: DVec3,
    pub sectors: usize,
    /// The two cut faces; a turn by one sector brings the first onto the
    /// second.
    pub low: Vec<BodyFace>,
    pub high: Vec<BodyFace>,
    /// rad/s.
    pub speed: f64,
    /// Beside the pull of the turning.
    pub loads: Vec<Load>,
}

impl WheelPlan {
    /// The load of its turning, if it turns.
    fn spin(&self) -> Option<Load> {
        (self.speed != 0.0).then_some(Load::Spin {
            point: self.point,
            direction: self.direction,
            speed: self.speed,
            spin_up: 0.0,
        })
    }
}

/// The static state of a sector.
#[derive(Clone, Debug)]
pub struct WheelState {
    pub shape: Shape,
    /// mm, per node.
    pub displacement: Vec<DVec3>,
    /// xx yy zz yz xz xy, MPa, averaged at each node over its
    /// elements in the whole wheel.
    pub stress: Vec<[f64; 6]>,
    pub von_mises: Vec<f64>,
    /// What is left of the equations over the loads.
    pub remainder: f64,
    pub(super) state: Prestress,
}

/// A mode of the whole wheel.
#[derive(Clone, Debug)]
pub struct WheelShape {
    pub diameters: usize,
    /// Its number among those with these nodal diameters, from 1.
    pub number: usize,
    /// Hz, seen from the wheel.
    pub frequency: f64,
    /// 1: its wave runs with the turning, -1: against it; 0: stands for both.
    pub runs: i8,
    /// The sector at the start and a quarter of a wave later; the longest 1.
    pub shape: [Vec<DVec3>; 2],
    pub remainder: f64,
}

/// What the engine needs, made once from the plan.
pub(super) struct Made<'a> {
    mesh: &'a Mesh,
    problem: Problem,
    /// The beds under elastic supports, which turn with the wheel.
    beds: Springs,
    axis: Axis,
    low: Vec<String>,
    high: Vec<String>,
    count: usize,
}

impl<'a> Made<'a> {
    pub fn new(
        structure: &Structure,
        meshed: &'a Meshed,
        plan: &WheelPlan,
    ) -> Result<Made<'a>, AnalysisError> {
        check(structure)?;
        refuse_any(structure, "a bladed wheel")?;
        let restraints = restraints(structure);
        if restraints.is_empty() {
            return Err(AnalysisError::FreeToMove(2));
        }
        let is_bed = |r: &Restraint| matches!(r.hold, Hold::Elastic { .. });
        let (on_beds, restraints): (Vec<_>, Vec<_>) = restraints.into_iter().partition(is_bed);
        if !is_one(structure) || need_conditions(&restraints) {
            return Err(refuse(
                "a sector is one body, held by clamps, sliding faces, blocked directions and \
                 elastic supports"
                    .into(),
            ));
        }
        let body = &structure.bodies[0];
        let mut problem = unloaded(body.material);
        problem.placed = laws(structure, &[meshed])?.swap_remove(0);
        hold(body.solid, &restraints, &meshed.mesh, &mut problem).map_err(solve_error)?;
        let mut beds = Springs::default();
        for r in &on_beds {
            for &face in &r.faces {
                bed(r.hold, face, &meshed.mesh, &mut beds).map_err(|e| refuse(e.to_string()))?;
            }
        }
        let sets = |faces: &[BodyFace]| faces.iter().map(|f| set(f.face)).collect();
        Ok(Made {
            mesh: &meshed.mesh,
            problem,
            beds,
            axis: Axis::new(plan.point.into(), plan.direction.into())
                .map_err(|e| refuse(e.to_string()))?,
            low: sets(&plan.low),
            high: sets(&plan.high),
            count: plan.sectors,
        })
    }

    /// The part of the stress that stands for an even strain of its warmth:
    /// warming alone makes no stress.
    pub fn held_back(&self, structure: &Structure, free_strain: f64) -> f64 {
        let m = structure.bodies[0].material;
        m.young / (1.0 - 2.0 * m.poisson) * free_strain
    }

    pub fn sector(&self) -> engine::Sector<'_> {
        engine::Sector {
            mesh: self.mesh,
            problem: &self.problem,
            springs: (!self.beds.is_empty()).then_some(&self.beds),
            axis: self.axis,
            count: self.count,
            low: &self.low,
            high: &self.high,
        }
    }
}

/// The wheel with its turning and the loads of the plan, and the even strain
/// of its warmth.
pub(super) fn loaded<'a>(
    structure: &Structure,
    meshed: &'a Meshed,
    plan: &WheelPlan,
) -> Result<(Made<'a>, f64), AnalysisError> {
    let mut made = Made::new(structure, meshed, plan)?;
    let mut loads = plan.loads.clone();
    loads.extend(plan.spin());
    check_loads(structure, &loads)?;
    let mut own =
        body_loads(structure, std::slice::from_ref(&*meshed.mesh), &loads)?.swap_remove(0);
    if let Some(law) = &made.problem.placed {
        let warm = law.free_load(&meshed.mesh).map_err(solve_error)?;
        own.forces.iter_mut().zip(warm).for_each(|(a, b)| *a += b);
    }
    let forces = (0u32..).zip(own.forces.chunks_exact(3));
    let nodal = forces.map(|(node, f)| kangal_fe::Load::Nodal {
        node,
        force: [f[0], f[1], f[2]],
    });
    made.problem.loads.extend(nodal);
    let strain = own.free_strain();
    Ok((made, strain))
}

/// The state of a wheel under its turning and the loads of the plan.
pub fn compute_wheel_on(
    structure: &Structure,
    meshed: &Meshed,
    plan: &WheelPlan,
    watch: &mut Watch,
) -> Result<WheelState, AnalysisError> {
    let (made, free_strain) = loaded(structure, meshed, plan)?;
    start(watch, Stage::Solve)?;
    let found = engine::wheel_state(made.sector(), &options(&watch.stopped))
        .map_err(|e| loaded_error(e, UNSTABLE))?;
    let recovered = engine::sector_stress(&made.sector(), &found.solution, &watch.stopped)
        .map_err(|e| loaded_error(e, UNSTABLE))?;
    let heat = made.held_back(structure, free_strain);
    let stress: Vec<[f64; 6]> = (recovered.iter())
        .map(|s| std::array::from_fn(|i| if i < 3 { s[i] - heat } else { s[i] }))
        .collect();
    Ok(WheelState {
        shape: Shape::of(&[meshed]),
        displacement: vectors(&found.solution.displacement),
        von_mises: stress.iter().map(|s| kangal_post::von_mises(s)).collect(),
        stress,
        remainder: found.remainder,
        state: Prestress {
            displacement: found.solution.displacement,
            free_strain,
            pull: match plan.spin() {
                Some(spin) => turns::softening(&[spin], 0),
                None => [0.0; 9],
            },
            ..Prestress::default()
        },
    })
}

pub(super) const UNSTABLE: &str =
    "under these loads the wheel has no stable shape: it would buckle";

/// The lowest `modes` modes for each of `diameters` (0 to half the number of
/// sectors), under the stress of `state`.
pub fn compute_wheel_modes_on(
    structure: &Structure,
    meshed: &Meshed,
    plan: &WheelPlan,
    state: Option<&WheelState>,
    diameters: &[usize],
    modes: usize,
    watch: &mut Watch,
) -> Result<Vec<WheelShape>, AnalysisError> {
    if !(1..=MAX_MODES).contains(&modes) {
        return Err(AnalysisError::BadInput("the number of modes"));
    }
    let made = Made::new(structure, meshed, plan)?;
    let density = density(&structure.bodies[0], "its frequencies")? * TONNE_PER_MM3;
    let mut out = Vec::new();
    for &h in diameters {
        start(watch, Stage::Solve)?;
        let turns = plan.speed != 0.0;
        let request = WheelRequest {
            density,
            // The Coriolis forces mix the modes.
            count: if turns { modes + 4 } else { modes },
            diameters: &[h],
            stress: state.map(|s| &s.state),
            speed: plan.speed,
        };
        let found = engine::wheel_modes(made.sector(), &request, &options(&watch.stopped))
            .map_err(|e| loaded_error(e, UNSTABLE))?;
        let split = turns && found.first().is_some_and(|m| !m.im.is_empty());
        let kept = if split { 2 * modes } else { modes };
        out.extend(found.into_iter().take(kept).enumerate().map(|(i, m)| {
            let still = || vec![0.0; m.re.len()];
            let im = if m.im.is_empty() { still() } else { m.im };
            let mut shape = [vectors(&m.re), vectors(&im)];
            let longest = shape
                .iter()
                .flatten()
                .map(|d| d.length())
                .fold(0.0, f64::max);
            shape.iter_mut().flatten().for_each(|d| *d /= longest);
            WheelShape {
                diameters: h,
                number: if split { i / 2 } else { i } + 1,
                frequency: m.omega / TAU,
                runs: m.runs,
                shape,
                remainder: m.remainder,
            }
        }));
    }
    Ok(out)
}
