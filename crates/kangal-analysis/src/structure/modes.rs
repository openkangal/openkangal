// SPDX-License-Identifier: AGPL-3.0-or-later
//! The natural frequencies of several bodies, free of load or about the
//! state of a static case (docs/design/analysis-bodies.md, "Frequencies").

use super::by_place::{has_any, laws, place};
use super::check::{check, density, refuse};
use super::joints::{add_joints, coupling_error, sides_of, Parts};
use super::loads::{of_body, uneven_strain};
use super::loose::{freedom_unheld, motions_as_one, Freedom};
use super::one_body::{is_one, restraints};
use super::statics::{add_skin, model_of_bodies, places};
use super::{
    masses, mesh_structure, turns, BodyRange, FaceJoint, JointKind, JointState, Load, Structure,
    StructureModes, StructureResult, DIRECT_NODES,
};
use crate::compute::start;
use crate::frequency::{compute_frequency, mode, FrequencyCase, TONNE_PER_MM3};
use crate::loads::free_strain;
use crate::supports::need_conditions;
use crate::{AnalysisError, FrequencyResult, Meshed, Stage, Watch, MAX_MODES};
use kangal_fe::coupling::{ModeRequest, ModelOptions, RigidMotion};
use kangal_fe::Prestress;
use kangal_field::Mesh;

/// Computes the lowest `modes` natural frequencies. A joint that can open
/// counts as it stands without load: its touching part stays together.
/// Motions as one rigid piece that nothing holds are left out, with a note.
pub fn compute_structure_modes(
    structure: &Structure,
    modes: usize,
    watch: &mut Watch,
) -> Result<StructureModes, AnalysisError> {
    check_modes(structure, modes)?;
    let meshed = mesh_structure(structure, watch)?;
    compute_structure_modes_on(structure, &meshed.iter().collect::<Vec<_>>(), modes, watch)
}

/// [`compute_structure_modes`] on the meshes of [`mesh_structure`].
pub fn compute_structure_modes_on(
    structure: &Structure,
    meshed: &[&Meshed],
    modes: usize,
    watch: &mut Watch,
) -> Result<StructureModes, AnalysisError> {
    check_modes(structure, modes)?;
    check_meshes(structure, meshed)?;
    let plain = !need_conditions(&restraints(structure)) && !has_any(structure);
    if is_one(structure) && plain {
        return modes_of_one(structure, meshed[0], modes, watch);
    }
    vibrate(structure, meshed, None, modes, watch)
}

/// The frequencies of a structure under load: `state` is the static result
/// for `loads` on the same meshes. Tension makes parts stiffer against
/// motions across it, pressure softer; what turns is softer in the plane of its
/// turning, for it is pulled further out where it moves out; faces that parted
/// stay apart, those that touch stay together.
pub fn compute_loaded_modes_on(
    structure: &Structure,
    meshed: &[&Meshed],
    loads: &[Load],
    state: &StructureResult,
    modes: usize,
    watch: &mut Watch,
) -> Result<StructureModes, AnalysisError> {
    check_modes(structure, modes)?;
    check_meshes(structure, meshed)?;
    let nodes: usize = meshed.iter().map(|m| m.nodes()).sum();
    if state.field.displacement.len() != nodes || state.joints.len() != structure.joints.len() {
        return Err(AnalysisError::BadInput(
            "the static result belongs to other bodies or meshes",
        ));
    }
    vibrate(structure, meshed, Some((loads, state)), modes, watch)
}

fn check_modes(structure: &Structure, modes: usize) -> Result<(), AnalysisError> {
    check(structure)?;
    if !(1..=MAX_MODES).contains(&modes) {
        return Err(AnalysisError::BadInput("the number of modes"));
    }
    (structure.bodies.iter()).try_for_each(|b| density(b, "its frequencies").map(|_| ()))
}

fn check_meshes(structure: &Structure, meshed: &[&Meshed]) -> Result<(), AnalysisError> {
    if meshed.len() == structure.bodies.len() {
        Ok(())
    } else {
        Err(AnalysisError::BadInput("not every body has its mesh"))
    }
}

fn modes_of_one(
    structure: &Structure,
    meshed: &Meshed,
    modes: usize,
    watch: &mut Watch,
) -> Result<StructureModes, AnalysisError> {
    let body = &structure.bodies[0];
    let case = FrequencyCase {
        solid: body.solid,
        material: body.material,
        density: density(body, "its frequencies")?,
        mesh: body.mesh.clone(),
        restraints: restraints(structure),
        modes,
    };
    let field = compute_frequency(meshed, &case, watch)?;
    Ok(StructureModes {
        bodies: vec![BodyRange {
            nodes: 0..field.nodes.len(),
            skin: 0..field.skin.len(),
        }],
        notes: field.note_of_free().into_iter().collect(),
        field,
    })
}

type State<'a> = (&'a [Load], &'a StructureResult);

fn vibrate(
    structure: &Structure,
    meshed: &[&Meshed],
    state: Option<State>,
    modes: usize,
    watch: &mut Watch,
) -> Result<StructureModes, AnalysisError> {
    start(watch, Stage::Solve)?;
    let originals: Vec<&Mesh> = meshed.iter().map(|m| &*m.mesh).collect();
    let mut meshes: Vec<Mesh> = originals.iter().map(|m| (*m).clone()).collect();
    let (standing, mut notes) = standing(structure, state);
    let sides = sides_of(&standing, &mut meshes)?;
    let mut model = model_of_bodies(&standing, meshes)?;
    place(&mut model, &laws(structure, meshed)?);
    let parts = add_joints(&standing, &sides, &mut model, true)?;
    masses::add_to(&standing, &mut model)?;
    let joined = without_apart(&standing, &parts, &mut notes);
    let free = freedom_unheld(&joined)?;
    // The bodies as one, and then one against the other.
    let as_one = motions_as_one(&joined).1.len();
    notes.extend(note_of(&free, as_one));

    let densities: Vec<f64> = (structure.bodies.iter())
        .map(|b| density(b, "its frequencies").map(|d| d * TONNE_PER_MM3))
        .collect::<Result<_, _>>()?;
    let stress = state.map(|s| prestress(structure, s)).transpose()?;
    let free = motions(&free);
    if let Some((loads, _)) = state {
        turns::check_free(loads, &free)?;
        turns::left_out(loads, &mut notes);
    }
    let request = ModeRequest {
        densities: &densities,
        count: modes,
        free: &free,
        stress: stress.as_deref(),
    };
    let options = ModelOptions {
        memory: kangal_limits::memory(),
        direct_nodes: DIRECT_NODES,
        stopped: &watch.stopped,
    };
    let found = model
        .modes(&request, &options)
        .map_err(|e| failed(e, state.map(|s| turns::turns(s.0))))?;

    let mut out = StructureModes {
        field: FrequencyResult {
            nodes: Vec::new(),
            skin: Vec::new(),
            elements: originals.iter().map(|m| m.element_count()).sum(),
            mass: 1000.0 * found.mass,
            modes: found.modes.iter().map(mode).collect(),
            free: as_one,
        },
        bodies: Vec::new(),
        notes,
    };
    for mesh in originals {
        let first = out.field.nodes.len();
        let skin = add_skin(&mut out.field.skin, mesh, first);
        out.field.nodes.extend(places(mesh));
        let nodes = first..out.field.nodes.len();
        out.bodies.push(BodyRange { nodes, skin });
    }
    let good = |m: &crate::Mode| m.frequency.is_finite() && m.shape.iter().all(|d| d.is_finite());
    if out.field.modes.iter().all(good) {
        out.notes.extend(out.field.note_of_free());
        Ok(out)
    } else {
        Err(AnalysisError::Solve("the result is not finite".into()))
    }
}

/// `turns`: under loads, and whether they turn something.
fn failed(e: kangal_fe::coupling::CouplingError, turns: Option<bool>) -> AnalysisError {
    use kangal_fe::coupling::CouplingError::Solve;
    use kangal_linsolve::SolveError::NotPositiveDefinite;
    match turns.filter(|_| e == Solve(NotPositiveDefinite)) {
        Some(false) => refuse(
            "under these loads the parts have no stable shape: they would buckle before they \
             vibrate"
                .into(),
        ),
        Some(true) => refuse(super::turning::UNSTABLE.into()),
        None => coupling_error("the joints", e),
    }
}

/// The structure with the joints as they hold in the vibration, and what to
/// say about it.
fn standing<'a>(structure: &Structure<'a>, state: Option<State>) -> (Structure<'a>, Vec<String>) {
    let mut out = structure.clone();
    let mut notes = Vec::new();
    if let Some((_, result)) = state {
        let mut results = result.joints.iter();
        out.joints
            .retain(|_| results.next().is_none_or(|r| r.state != JointState::Open));
    }
    for joint in &out.joints {
        let JointKind::Faces { behaviour, .. } = &joint.kind else {
            continue;
        };
        if behaviour.opens() {
            let slides = matches!(behaviour, FaceJoint::Touching | FaceJoint::Friction(0.0));
            let how = if slides {
                "but may slide"
            } else {
                "and do not slide"
            };
            notes.push(format!(
                "{}: a vibration is small, so the faces that touch stay together {how}",
                joint.name
            ));
        }
    }
    if out
        .joints
        .iter()
        .any(|j| matches!(j.kind, JointKind::Bolt(_)))
    {
        notes.push("bolts count with their stiffness, not with their mass".into());
    }
    (out, notes)
}

/// Leaves out the joints whose faces do not touch.
fn without_apart<'a>(
    structure: &Structure<'a>,
    parts: &[Parts],
    notes: &mut Vec<String>,
) -> Structure<'a> {
    let mut out = structure.clone();
    out.joints.clear();
    for (joint, parts) in structure.joints.iter().zip(parts) {
        if matches!(parts, Parts::Apart) {
            notes.push(format!(
                "{}: the faces do not touch without load, so the joint does not count",
                joint.name
            ));
        } else {
            out.joints.push(joint.clone());
        }
    }
    out
}

/// What the user should know about motions without any resistance.
fn note_of(free: &Freedom, whole: usize) -> Option<String> {
    let more = free.always.len().saturating_sub(whole);
    (more > 0).then(|| {
        format!(
            "the bodies can move against each other in {more} way(s) without any resistance; \
             these motions have no frequency and are not listed"
        )
    })
}

fn motions(free: &Freedom) -> Vec<Vec<RigidMotion>> {
    let of = |m: &super::loose::FreeMotion| {
        let bodies = m.of_body.iter().zip(&free.frames);
        bodies
            .map(|(r, frame)| RigidMotion {
                shift: r.shift.into(),
                turn: (r.turn / frame.radius).into(),
                about: frame.centre.into(),
            })
            .collect()
    };
    free.always.iter().map(of).collect()
}

/// The state of every body in a static result for the loads.
pub(super) fn prestress(
    structure: &Structure,
    (loads, result): State,
) -> Result<Vec<Prestress>, AnalysisError> {
    let of = |(b, range): (usize, &BodyRange)| {
        let own = &result.field.displacement[range.nodes.clone()];
        Ok(Prestress {
            displacement: own.iter().flat_map(|d| d.to_array()).collect(),
            free_strain: free_strain(&of_body(structure, b, loads)?),
            uneven_strain: uneven_strain(loads, b),
            pull: turns::softening(loads, b),
        })
    };
    result.bodies.iter().enumerate().map(of).collect()
}
