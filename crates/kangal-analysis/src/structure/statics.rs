// SPDX-License-Identifier: AGPL-3.0-or-later
//! The static case of several bodies: check, mesh, join, solve, and put the
//! results of the bodies one after the other
//! (docs/design/analysis-bodies.md).

use super::by_place::{has_any, laws, place};
use super::carried;
use super::check::{check, check_loads};
use super::floating::{freedom_of, with_inertia, Balance, Floating};
use super::held::held;
use super::joints::{add_joints, coupling_error, sides_of, Parts};
use super::loads::{body_loads, is_by_nodes, BodyLoad};
use super::loose::{unloaded_motions, Freedom};
use super::one_body::{compute_one, is_one};
use super::outcome::{fastened, joint_results};
use super::{mesh_structure, BodyRange, Load, Structure, StructureResult, DIRECT_NODES};
use crate::compute::{
    condition_error, heat_energy, largest, solve_error, start, stresses, unloaded, vectors,
};
use crate::reactions::reactions;
use crate::rounding::Rounding;
use crate::skin::skin;
use crate::supports::{support, Into};
use crate::{AnalysisError, Meshed, Stage, StaticResult, Watch};
use glam::DVec3;
use kangal_fe::conditions::{LoadVector, Rests, Springs, Supports};
use kangal_fe::coupling::{Model, ModelOptions, ModelSolution};
use kangal_fe::directions::Placed;
use kangal_field::Mesh;
use std::ops::Range;
use std::sync::Arc;

/// Refuses what cannot be computed before the time for the meshes is spent.
pub fn check_structure(structure: &Structure, loads: &[Load]) -> Result<(), AnalysisError> {
    check(structure)?;
    check_loads(structure, loads)?;
    if !is_one(structure) {
        freedom_of(structure)?;
    }
    Ok(())
}

/// Computes displacements, stresses and what the joints carry under
/// `loads`. [`Stage::Mesh`] comes once for each body; when joints can part,
/// [`Stage::Solve`] comes again with each step.
pub fn compute_structure(
    structure: &Structure,
    loads: &[Load],
    watch: &mut Watch,
) -> Result<StructureResult, AnalysisError> {
    check_structure(structure, loads)?;
    let meshed = mesh_structure(structure, watch)?;
    compute_structure_on(structure, &meshed.iter().collect::<Vec<_>>(), loads, watch)
}

/// [`compute_structure`] on the meshes of [`mesh_structure`], in the order of
/// the bodies.
pub fn compute_structure_on(
    structure: &Structure,
    meshed: &[&Meshed],
    loads: &[Load],
    watch: &mut Watch,
) -> Result<StructureResult, AnalysisError> {
    check(structure)?;
    if meshed.len() != structure.bodies.len() {
        return Err(AnalysisError::BadInput("not every body has its mesh"));
    }
    if is_one(structure) && !is_by_nodes(loads) && !has_any(structure) {
        return compute_one(structure, meshed[0], loads, watch);
    }
    check_loads(structure, loads)?;
    let free = freedom_of(structure)?;
    start(watch, Stage::Solve)?;
    let joined = Joined::new(structure, meshed, loads, &free)?;
    let options = ModelOptions {
        memory: kangal_limits::memory(),
        direct_nodes: DIRECT_NODES,
        stopped: &watch.stopped,
    };
    let stage = &mut *watch.stage;
    let mut first = true;
    let mut step = |_| std::mem::replace(&mut first, false) || stage(Stage::Solve);
    let mut solved = (joined.model.solve_with(&options, &mut step))
        .map_err(|e| coupling_error("the joints", e))?;
    joined.refuse_slipping(structure, &solved)?;
    if let Some(balance) = &joined.balance {
        balance.settle(&mut solved.bodies);
    }
    start(watch, Stage::Stress)?;
    joined.results(structure, &solved, watch)
}

/// The problem of the element layer and what belongs to it.
pub(super) struct Joined<'a> {
    meshes: Vec<&'a Mesh>,
    pub(super) model: Model,
    parts: Vec<Parts>,
    loads: Vec<BodyLoad>,
    /// Of bodies nothing holds.
    balance: Option<Balance>,
    /// Of the bodies whose material follows the place.
    laws: Vec<Option<Arc<Placed>>>,
    pub(super) notes: Vec<String>,
}

/// The bodies as they come from the mesher, with supports and beds.
pub(super) fn model_of_bodies(
    structure: &Structure,
    meshes: Vec<Mesh>,
) -> Result<Model, AnalysisError> {
    let mut model = Model::default();
    for (body, mesh) in structure.bodies.iter().zip(meshes) {
        model.body(body.name.clone(), mesh, unloaded(body.material));
    }
    for r in &structure.restraints {
        for (b, own) in r.by_body() {
            let to = &mut model.bodies[b];
            let into = (&mut to.supports, &mut to.beds, &mut to.rests);
            hold(structure, (b, own), &to.mesh, into)?;
        }
    }
    Ok(model)
}

/// Where the supports of a body go.
type Held<'h> = (&'h mut Supports, &'h mut Springs, &'h mut Rests);

/// Adds what a restraint is on body `b` to what holds that body.
pub(super) fn hold(
    structure: &Structure,
    (b, own): (usize, crate::Restraint),
    mesh: &Mesh,
    (supports, springs, rests): Held,
) -> Result<(), AnalysisError> {
    let into = Into {
        supports,
        springs,
        rests,
    };
    let body = &structure.bodies[b];
    support(body.solid, &[own], mesh, body.material.young, into).map_err(condition_error)
}

impl<'a> Joined<'a> {
    pub(super) fn new(
        structure: &Structure,
        meshed: &[&'a Meshed],
        loads: &[Load],
        free: &Freedom,
    ) -> Result<Joined<'a>, AnalysisError> {
        let originals: Vec<&Mesh> = meshed.iter().map(|m| &*m.mesh).collect();
        let mut meshes: Vec<Mesh> = originals.iter().map(|m| (*m).clone()).collect();
        let loads_given = loads;
        let (loads, balance) = with_inertia(structure, &meshes, loads)?;
        let laws = laws(structure, meshed)?;
        let mut loads = body_loads(structure, &meshes, &loads)?;
        for ((load, law), mesh) in loads.iter_mut().zip(&laws).zip(&meshes) {
            if let Some(law) = law {
                let own = law.free_load(mesh).map_err(solve_error)?;
                load.forces.iter_mut().zip(own).for_each(|(a, b)| *a += b);
            }
        }
        let nodes: Vec<Vec<DVec3>> = meshes.iter().map(places).collect();
        let forces: Vec<Vec<DVec3>> = loads.iter().map(|l| vectors(&l.forces)).collect();
        let mut notes = unloaded_motions(structure, free, &nodes, &forces)?;
        notes.extend(balance.as_ref().map(Balance::note));
        let sides = sides_of(structure, &mut meshes)?;
        let mut model = carried::model(structure, meshes, loads_given)?;
        place(&mut model, &laws);
        for ((body, load), floats) in model.bodies.iter_mut().zip(&loads).zip(&free.floating) {
            body.floats = *floats;
            let vector =
                LoadVector::of(&body.mesh, load.forces.clone()).map_err(condition_error)?;
            body.problem.loads = vector.to_loads();
        }
        if let Some(balance) = &balance {
            balance.hold(structure.floating, &mut model)?;
        }
        let parts = add_joints(structure, &sides, &mut model, false)?;
        Ok(Joined {
            meshes: originals,
            model,
            parts,
            loads,
            balance,
            laws,
            notes,
        })
    }

    /// Refuses a solution in which only the weak springs hold a body.
    pub(super) fn refuse_slipping(
        &self,
        structure: &Structure,
        solved: &ModelSolution,
    ) -> Result<(), AnalysisError> {
        let applied = |l: &BodyLoad| vectors(&l.forces).iter().map(|f| f.length()).sum::<f64>();
        let mut size: f64 = self.loads.iter().map(applied).sum();
        size += self
            .model
            .bolts
            .iter()
            .filter_map(|b| b.preload)
            .sum::<f64>();
        let joints = solved
            .contacts
            .iter()
            .map(|c| DVec3::from(c.carried.force).length());
        let size = joints.fold(size, f64::max);
        let slipping = |k: &f64| *k > 1e-3 * size;
        let kept: f64 = solved.bodies.iter().map(|s| s.kept).sum();
        if self.balance.is_some() && structure.floating == Floating::WeakSprings && slipping(&kept)
        {
            return Err(super::check::refuse(format!(
                "the loads do not balance each other: the weak springs would have to hold {kept:.3} \
                 N. Hold the part, or let its inertia balance the loads"
            )));
        }
        let loose: Vec<&str> = (structure.bodies.iter().zip(&solved.bodies))
            .filter(|(_, s)| slipping(&s.kept))
            .map(|(b, _)| b.name.as_str())
            .collect();
        if loose.is_empty() {
            return Ok(());
        }
        Err(super::check::refuse(format!(
            "{} does not stay in place: under these loads the joints that can part or slide do \
             not hold it",
            loose.join(", ")
        )))
    }

    fn results(
        self,
        structure: &Structure,
        solved: &ModelSolution,
        watch: &mut Watch,
    ) -> Result<StructureResult, AnalysisError> {
        let mut out = Collected::default();
        for b in 0..structure.bodies.len() {
            out.add(structure, b, &self, solved, watch)?;
        }
        if (watch.stopped)() {
            return Err(AnalysisError::Stopped);
        }
        let finite = out.displacement.iter().all(|d| d.is_finite())
            && out.von_mises.iter().all(|s| s.is_finite());
        if !finite {
            return Err(AnalysisError::Solve("the result is not finite".into()));
        }
        let mut notes = self.notes;
        let joints = joint_results(structure, &self.parts, &self.model, solved, &mut notes);
        let fastened = fastened(&self.parts, &self.model, &solved.joints, |i| {
            solved.contacts[i].bonding
        });
        let held = held(structure, &self.meshes)?;
        let inertia = self.balance.as_ref().map_or(DVec3::ZERO, |b| b.force);
        let rounding = Rounding {
            stress: 0.0,
            force: out.rounding,
        };
        let field = StaticResult {
            max_displacement: largest(&out.nodes, out.displacement.iter().map(|d| d.length())),
            max_von_mises: largest(&out.nodes, out.von_mises.iter().copied()),
            energy: out.energy,
            applied: rounding.clean(out.applied - inertia),
            reaction: rounding.clean(out.holding.iter().sum::<DVec3>() + inertia),
            reactions: rounding.clean_each(reactions(&held, &self.meshes, &out.holding)?),
            error: out.error.map(|[error, norm]| percent(error, norm)),
            nodes: out.nodes,
            displacement: out.displacement,
            von_mises: out.von_mises,
            stress: out.stress,
            skin: out.skin,
            elements: out.elements,
        };
        Ok(StructureResult {
            field,
            bodies: out.bodies,
            joints,
            fastened,
            pressure: out.pressure,
            steps: solved.steps,
            notes,
        })
    }
}

/// The error against the energy norm of the corrected solution, from the
/// squares of both.
fn percent(error: f64, norm: f64) -> f64 {
    let total = (error + norm).sqrt();
    if total > 0.0 {
        100.0 * error.sqrt() / total
    } else {
        0.0
    }
}

pub(crate) fn places(mesh: &Mesh) -> Vec<DVec3> {
    mesh.nodes.iter().copied().map(DVec3::from).collect()
}

/// Appends the skin of `mesh`, whose first node becomes `first`.
pub(crate) fn add_skin(out: &mut Vec<[u32; 3]>, mesh: &Mesh, first: usize) -> Range<usize> {
    let begin = out.len();
    out.extend(skin(mesh).iter().map(|t| t.map(|n| n + first as u32)));
    begin..out.len()
}

/// The results of the bodies, one after the other.
#[derive(Default)]
struct Collected {
    bodies: Vec<BodyRange>,
    nodes: Vec<DVec3>,
    displacement: Vec<DVec3>,
    stress: Vec<[f64; 6]>,
    von_mises: Vec<f64>,
    skin: Vec<[u32; 3]>,
    pressure: Vec<f64>,
    /// The forces of the restraints on the nodes.
    holding: Vec<DVec3>,
    elements: usize,
    energy: f64,
    applied: DVec3,
    /// N below which a sum of forces says nothing.
    rounding: f64,
    /// The squares of the error and of the solution in the energy norm.
    error: Option<[f64; 2]>,
}

impl Collected {
    fn add(
        &mut self,
        structure: &Structure,
        b: usize,
        joined: &Joined,
        solved: &ModelSolution,
        watch: &Watch,
    ) -> Result<(), AnalysisError> {
        let (own, load) = (&solved.bodies[b], &joined.loads[b]);
        let (material, problem) = (
            structure.bodies[b].material,
            &joined.model.bodies[b].problem,
        );
        let (mesh, u) = (joined.meshes[b], &own.solution.displacement);
        let free = load.free_strain();
        let law = joined.laws[b].as_deref();
        let mut stress = match &load.warmed {
            Some((w, _)) if law.is_none() => w.stresses(&own.mesh, material, free, u)?,
            _ => stresses(&own.mesh, problem, &own.solution, free, &watch.stopped)?,
        };
        let uneven = load.warmed.iter().flat_map(|w| &w.0.strain);
        let most = kangal_field::largest(uneven.map(|e| (e + free).abs())).max(free.abs());
        let rounding = Rounding::of(material, mesh, u, most);
        let idle = rounding.is_all(&stress);
        if idle {
            stress.fill([0.0; 6]);
        }
        self.rounding += rounding.force;

        let along = |f: &[f64]| f.iter().zip(u).map(|(f, u)| f * u).sum::<f64>();
        self.energy += match (law, &load.warmed) {
            (Some(law), _) => {
                let warm = law.free_load(&own.mesh).map_err(solve_error)?;
                let pressed = law.free_energy(&own.mesh).map_err(solve_error)?;
                0.5 * along(&own.inner) - along(&warm) + pressed
            }
            (None, Some((w, heat))) => {
                0.5 * along(&own.inner) + w.energy(mesh, material, free, heat, u)
            }
            (None, None) => {
                0.5 * along(&own.inner) + heat_energy(mesh, material, free, load.heat.as_ref(), u)?
            }
        };
        let estimate = match law {
            Some(law) => law.error(&own.mesh, u, &watch.stopped).ok(),
            None => load.error(material, &own.mesh, u, &watch.stopped),
        };
        let squares = estimate.map(|e| match idle {
            true => [0.0; 2],
            false => [e.error * e.error, e.norm * e.norm],
        });
        let before = if b == 0 { Some([0.0; 2]) } else { self.error };
        self.error = (before.zip(squares)).map(|(a, b)| [a[0] + b[0], a[1] + b[1]]);

        let first = self.nodes.len();
        let skin = add_skin(&mut self.skin, mesh, first);
        self.nodes.extend(places(mesh));
        self.bodies.push(BodyRange {
            nodes: first..self.nodes.len(),
            skin,
        });
        self.displacement.extend(vectors(u));
        self.von_mises
            .extend(stress.iter().map(kangal_fe::von_mises));
        self.stress.extend(stress);
        self.pressure.extend(&own.pressure);
        let supports = vectors(&own.solution.reaction);
        let beds = vectors(&own.beds);
        self.holding
            .extend(supports.iter().zip(beds).map(|(a, b)| *a + b));
        self.elements += mesh.element_count();
        self.applied += vectors(&load.forces).into_iter().sum::<DVec3>();
        Ok(())
    }
}
