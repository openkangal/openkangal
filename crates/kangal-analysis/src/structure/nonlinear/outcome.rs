// SPDX-License-Identifier: AGPL-3.0-or-later
//! The kept steps of a nonlinear case as fields of all bodies together
//! (docs/design/nonlinear.md, "Results").

use super::super::closed::{paths, told_at_rest};
use super::super::held::held;
use super::super::joints::Parts;
use super::super::outcome::{fastened, resultants};
use super::super::statics::{add_skin, places};
use super::super::{BodyRange, GlueResult, JointResult, JointState, Structure};
use super::problem::Problem;
use super::{NonlinearResult, NonlinearStep};
use crate::compute::{largest, vectors};
use crate::reactions::{reactions, Held};
use crate::{AnalysisError, Meshed, StaticResult};
use glam::DVec3;
use kangal_fe::nonlinear::{too_stiff, HistoryPoint, KeptStep, Outcome, Righted};
use kangal_field::Mesh;

/// What every step has in common.
struct Shape<'a> {
    made: &'a Problem,
    meshes: Vec<&'a Mesh>,
    nodes: Vec<DVec3>,
    skin: Vec<[u32; 3]>,
    elements: usize,
    held: Vec<Held>,
}

pub(super) fn results(
    structure: &Structure,
    meshed: &[&Meshed],
    made: &Problem,
    outcome: Outcome,
) -> Result<NonlinearResult, AnalysisError> {
    let meshes: Vec<&Mesh> = meshed.iter().map(|m| &*m.mesh).collect();
    let mut shape = Shape {
        made,
        nodes: Vec::new(),
        skin: Vec::new(),
        elements: meshes.iter().map(|m| m.element_count()).sum(),
        held: held(structure, &meshes)?,
        meshes,
    };
    let mut bodies = Vec::with_capacity(shape.meshes.len());
    for mesh in &shape.meshes {
        let first = shape.nodes.len();
        let skin = add_skin(&mut shape.skin, mesh, first);
        shape.nodes.extend(places(mesh));
        bodies.push(BodyRange {
            nodes: first..shape.nodes.len(),
            skin,
        });
    }
    let steps = (outcome.kept.iter())
        .map(|k| step(&shape, k, &outcome.history[k.history]))
        .collect::<Result<_, _>>()?;
    let states: Vec<_> = outcome.history.iter().map(|h| &h.rooms[..]).collect();
    let mut notes = told_at_rest(&made.rooms, &states);
    notes.extend(too_stiff_bodies(structure, &shape));
    notes.extend(put_right(&outcome.righted));
    let named = made.rooms.iter().map(|r| (&*r.name, r.outside));
    let rooms = paths(named, &states);
    Ok(NonlinearResult {
        history: outcome.history,
        steps,
        ending: outcome.ending,
        paused: outcome.paused,
        bodies,
        rooms,
        notes,
    })
}

/// What is said of elements that were put right on the way.
fn put_right(all: &[Righted]) -> Option<String> {
    let last = all.last()?;
    let left = kangal_field::largest(all.iter().map(|r| r.left));
    let drift = |r: &Righted| match r.strain {
        [was, now] if was > 0.0 => (now / was - 1.0).abs(),
        _ => 0.0,
    };
    let drift = kangal_field::largest(all.iter().map(drift));
    let mut text = format!(
        "elements were put right {} times, the last time at {:.0} % of stage {}: the worst went from \
         {:.2} to {:.2} of the ideal shape. At most {:.2} % of the forces were out of balance after \
         it and {:.2} % of the plastic strain was lost or gained. Inside the body the displacement is \
         that of the nodes, not of the material",
        all.len(),
        100.0 * last.at.part,
        last.at.stage + 1,
        last.worst[0],
        last.worst[1],
        100.0 * left,
        100.0 * drift
    );
    if left > ROUGH_LEFT || drift > ROUGH_DRIFT {
        text += ": that is much, take smaller elements";
    }
    Some(text)
}

/// From here on what was lost when elements were put right is much.
const ROUGH_LEFT: f64 = 0.05;
const ROUGH_DRIFT: f64 = 0.02;

/// Which bodies have elements that are too stiff for them, and what to choose.
fn too_stiff_bodies(structure: &Structure, shape: &Shape) -> Vec<String> {
    let bodies = structure.bodies.iter().zip(&shape.meshes);
    let found = bodies
        .zip(&shape.made.laws)
        .flat_map(|((body, mesh), law)| {
            let stiff = too_stiff(mesh, law).into_iter();
            stiff.map(|s| format!("{}: {s}", body.name))
        });
    found.collect()
}

fn step(
    shape: &Shape,
    kept: &KeptStep,
    point: &HistoryPoint,
) -> Result<NonlinearStep, AnalysisError> {
    let mut displacement = Vec::with_capacity(shape.nodes.len());
    let mut stress = Vec::with_capacity(shape.nodes.len());
    let mut holding = Vec::with_capacity(shape.nodes.len());
    let (mut plastic_strain, mut creep_strain, mut yielded) = (Vec::new(), Vec::new(), Vec::new());
    for own in &kept.bodies {
        displacement.extend(vectors(&own.displacement));
        stress.extend_from_slice(&own.stress);
        let (supports, beds) = (vectors(&own.reaction), vectors(&own.beds));
        holding.extend(supports.iter().zip(beds).map(|(a, b)| *a + b));
        plastic_strain.extend_from_slice(&own.plastic_strain);
        creep_strain.extend_from_slice(&own.creep_strain);
        yielded.extend_from_slice(&own.yielded);
    }
    let von_mises: Vec<f64> = stress.iter().map(kangal_fe::von_mises).collect();
    let field = StaticResult {
        max_displacement: largest(&shape.nodes, displacement.iter().map(|d| d.length())),
        max_von_mises: largest(&shape.nodes, von_mises.iter().copied()),
        energy: point.elastic_energy,
        applied: DVec3::from(point.applied),
        reaction: holding.iter().sum(),
        reactions: reactions(&shape.held, &shape.meshes, &holding)?,
        error: Some(100.0 * kept.stress_error),
        nodes: shape.nodes.clone(),
        skin: shape.skin.clone(),
        elements: shape.elements,
        displacement,
        von_mises,
        stress,
    };
    let (model, parts) = (&shape.made.model, &shape.made.parts);
    let bolts = parts
        .iter()
        .enumerate()
        .filter_map(|(joint, own)| match own {
            Parts::Bolt { bolt, .. } => Some((joint, kept.bolts[*bolt].clone())),
            _ => None,
        });
    let fastened = fastened(parts, model, &kept.joints, |i| kept.contacts[i].bonding);
    let mut joints = resultants(parts, model, &kept.joints);
    joints.extend(
        fastened
            .glue
            .iter()
            .map(|g| (g.joint, of_glue(shape, kept, g))),
    );
    joints.sort_by_key(|j| j.0);
    Ok(NonlinearStep {
        history: kept.history,
        field,
        bolts: bolts.collect(),
        fastened,
        joints,
        plastic_strain,
        creep_strain,
        contacts: kept.contacts[..shape.made.own.start].to_vec(),
        own: kept.contacts[shape.made.own.clone()].to_vec(),
        yielded,
        verdict: point.quality.verdict(kept.stress_error),
    })
}

/// What the faces that glue `g` joins carry together.
fn of_glue(shape: &Shape, kept: &KeptStep, g: &GlueResult) -> JointResult {
    let layers = match &shape.made.parts[g.joint] {
        Parts::Contacts(all) => all.as_slice(),
        _ => &[],
    };
    let own = || layers.iter().map(|&i| &kept.contacts[i]);
    let nodes = own().flat_map(|c| &c.pressure);
    JointResult {
        force: own().map(|c| DVec3::from(c.force)).sum(),
        moment: DVec3::ZERO,
        at: middle_of(own().flat_map(|c| &c.pressure), &shape.nodes),
        area: g.holds,
        pressure: nodes.map(|n| n.1).fold(0.0, kangal_field::larger),
        gap: own().map(|c| c.gap).fold(0.0, kangal_field::larger),
        tension: None,
        state: match (g.holds, g.gone) {
            (holds, _) if holds <= 0.0 => JointState::Open,
            (_, gone) if gone > 0.0 => JointState::PartlyOpen,
            _ => JointState::Holding,
        },
    }
}

fn middle_of<'a>(nodes: impl Iterator<Item = &'a (usize, f64)>, places: &[DVec3]) -> DVec3 {
    let sum = nodes.fold((DVec3::ZERO, 0.0), |s, n| (s.0 + places[n.0], s.1 + 1.0));
    sum.0 / f64::max(sum.1, 1.0)
}
