// SPDX-License-Identifier: AGPL-3.0-or-later
//! A static case of joined bodies as its adjoint needs it
//! (docs/design/adjoint.md, "Joined bodies"): one linear problem, whose
//! joints hold as they stand, that can be solved for other forces too.

use super::by_place::{refuse_any, Laid};
use super::check::{check, check_loads, refuse};
use super::floating::freedom_of;
use super::joints::coupling_error;
use super::linear::{can_open, moves, settled};
use super::loads::of_body;
use super::one_body::restraints;
use super::statics::Joined;
use super::{compute_structure_on, Floating, Joint, JointKind, Load, Structure, DIRECT_NODES};
use crate::compute::{solve_error, unloaded};
use crate::supports::need_conditions;
use crate::{AnalysisError, Meshed, StaticCase, Watch};
use glam::DVec3;
use kangal_fe::coupling::{BodySolution, Model, ModelOptions, ModelSolution};
use kangal_fe::Load as Nodal;
use kangal_field::Mesh;
use std::sync::Arc;

/// Displacements of faces that touch may differ by this part from those with
/// the joints held as they stand.
const ALIKE: f64 = 0.02;

/// A solved case with the problem that gave it.
pub(crate) struct Stood<'a> {
    model: Model,
    pub(crate) solved: ModelSolution,
    /// Each body with what acts on and holds it alone.
    pub(crate) bodies: Vec<StaticCase<'a>>,
    /// The faces of each body that the joints stand on.
    pub(crate) joined: Vec<Vec<u32>>,
    /// Those of them that lie on a face of another body.
    pub(crate) touching: Vec<Vec<u32>>,
    /// What was taken to hold though it can part.
    pub(crate) notes: Vec<String>,
    /// The material of each body, along its axes if it has any.
    pub(crate) laid: Vec<Laid>,
}

fn options<'a>(stopped: &'a fn() -> bool) -> ModelOptions<'a> {
    ModelOptions {
        memory: kangal_limits::memory(),
        direct_nodes: DIRECT_NODES,
        stopped,
    }
}

fn solve(model: &Model, watch: &Watch) -> Result<ModelSolution, AnalysisError> {
    model
        .solve_with(&options(&watch.stopped), &mut |_| true)
        .map_err(|e| coupling_error("the joints", e))
}

/// What of the case has no adjoint, in words.
fn not_followed(structure: &Structure, loads: &[Load]) -> Option<&'static str> {
    if structure.floating != Floating::Refused {
        return Some("a structure that nothing holds follows its own balance");
    }
    if moves(structure) || need_conditions(&restraints(structure)) {
        return Some("a support or connector is elastic or moves its faces");
    }
    let to_ground = |j: &Joint| match &j.kind {
        JointKind::Connector(c) => c.ends[1].is_empty() || c.rigid || c.within.is_some(),
        _ => false,
    };
    if structure.joints.iter().any(to_ground) {
        return Some(
            "a support from a point takes another part of its faces when the shape changes",
        );
    }
    let pulls = |j: &Joint| matches!(&j.kind, JointKind::Strut(s) if s.tension != 0.0);
    if structure.joints.iter().any(pulls) {
        return Some("a strut under tension pulls more or less when the shape changes");
    }
    loads.iter().find_map(|l| match l {
        Load::Warmed { .. } => Some("the temperatures of the bodies change with the shape too"),
        Load::Points { .. } | Load::Pressed(_) => {
            Some("the push of a flow, grains or a liquid changes with the shape too")
        }
        Load::Room(_) => Some("the pressure of a closed room changes with the shape too"),
        Load::Edges(_) => Some("a force on an edge goes with the edge"),
        Load::Spread(_) => {
            Some("a pressure that differs from place to place changes with the shape too")
        }
        Load::Opened { .. } => Some("the pressure in a crack goes with its faces"),
        Load::Carried { .. } => Some("a face moves as another study says"),
        Load::Faces { faces, action } => {
            let one = faces.iter().all(|f| f.body == faces[0].body);
            let is_spread = matches!(
                action,
                crate::Action::Force(_) | crate::Action::NormalForce(_)
            );
            (is_spread && !one)
                .then_some("a force is spread over faces of several bodies: give each its own")
        }
        Load::Gravity { .. } | Load::Spin { .. } | Load::Turning { .. } | Load::Heat { .. } => None,
    })
}

fn case_of<'a>(
    structure: &Structure<'a>,
    b: usize,
    loads: &[Load],
) -> Result<StaticCase<'a>, AnalysisError> {
    let body = &structure.bodies[b];
    let mut own = of_body(structure, b, loads)?;
    for l in loads {
        let Load::Faces { action, faces } = l else {
            continue;
        };
        let on: Vec<usize> = (faces.iter())
            .filter(|f| f.body == b)
            .map(|f| f.face)
            .collect();
        if !on.is_empty() {
            own.push(crate::Load {
                action: *action,
                faces: on,
            });
        }
    }
    let held = structure.restraints.iter().flat_map(|r| r.by_body());
    Ok(StaticCase {
        solid: body.solid,
        material: body.material,
        mesh: body.mesh.clone(),
        restraints: held.filter(|(own, _)| *own == b).map(|r| r.1).collect(),
        loads: own,
    })
}

/// The one body of `structure` with `loads` as a static case that can be followed.
pub fn alone<'a>(
    structure: &Structure<'a>,
    loads: &[Load],
) -> Result<StaticCase<'a>, AnalysisError> {
    check(structure)?;
    check_loads(structure, loads)?;
    if structure.bodies.len() != 1 {
        return Err(refuse("it is about one body only".into()));
    }
    if let Some(why) = not_followed(structure, loads) {
        return Err(refuse(format!("{why}: that is not computed yet")));
    }
    refuse_any(structure, "a shape that is changed step by step")?;
    case_of(structure, 0, loads)
}

/// Solves `loads` on `structure`; faces that can part are taken as they stand
/// under them, which is refused where it does not hold.
pub(crate) fn stood<'a>(
    structure: &Structure<'a>,
    meshed: &[&Meshed],
    loads: &[Load],
    watch: &mut Watch,
) -> Result<Stood<'a>, AnalysisError> {
    check(structure)?;
    check_loads(structure, loads)?;
    if meshed.len() != structure.bodies.len() {
        return Err(AnalysisError::BadInput("not every body has its mesh"));
    }
    if let Some(why) = not_followed(structure, loads) {
        return Err(refuse(format!("{why}: that is not computed yet")));
    }
    let mut notes = Vec::new();
    let state = match can_open(structure) {
        true => Some(compute_structure_on(structure, meshed, loads, watch)?),
        false => None,
    };
    let held = match &state {
        Some(state) => settled(structure, Some(state), &mut notes),
        None => structure.clone(),
    };
    let free = freedom_of(&held)?;
    let model = Joined::new(&held, meshed, loads, &free)?.model;
    let solved = solve(&model, watch)?;
    if let Some(state) = &state {
        let own = solved.bodies.iter();
        let own = own.flat_map(|b| b.solution.displacement.chunks_exact(3));
        let both = own.map(DVec3::from_slice).zip(&state.field.displacement);
        let (mut off, mut size) = (0.0, 0.0);
        for (a, b) in both {
            off += a.distance_squared(*b);
            size += b.length_squared();
        }
        if off.sqrt() > ALIKE * size.sqrt() {
            return Err(refuse(format!(
                "faces that touch part or slide in places: with the joints held as they stand the \
                 bodies move {:.0} % differently, so a change would not be right",
                100.0 * (off / size).sqrt()
            )));
        }
    }
    if model.bolts.iter().any(|b| b.preload.is_some()) {
        notes.push(
            "a tightened bolt keeps its free length: how much its tension follows a stiffer or \
             softer part is left out"
                .into(),
        );
    }
    let count = structure.bodies.len();
    let mut joined = vec![Vec::new(); count];
    let mut touching = vec![Vec::new(); count];
    for j in &structure.joints {
        let touches = matches!(j.kind, JointKind::Faces { .. });
        for f in j.kind.sides().into_iter().flatten() {
            joined[f.body].push(f.face as u32);
            if touches {
                touching[f.body].push(f.face as u32);
            }
        }
    }
    let one = |(body, own): (&super::Body, &BodySolution)| -> Result<Laid, AnalysisError> {
        let Some(law) = &body.by_place else {
            let own = unloaded(body.material).material.elastic();
            return Ok(Laid {
                elastic: own.map_err(solve_error)?,
                held: [0.0; 6],
                round: None,
            });
        };
        law.followed(&own.mesh).map_err(|e| match e {
            AnalysisError::Condition(why) => refuse(format!("{}: {why}", body.name)),
            e => e,
        })
    };
    let laid = structure.bodies.iter().zip(&solved.bodies).map(one);
    let laid = laid.collect::<Result<Vec<Laid>, AnalysisError>>()?;
    Ok(Stood {
        laid,
        bodies: (0..count)
            .map(|b| case_of(structure, b, loads))
            .collect::<Result<_, _>>()?,
        model,
        solved,
        joined,
        touching,
        notes,
    })
}

/// Displacements of the nodes of a body and the forces of its joints on them,
/// three values each.
pub(crate) struct Carried {
    pub(crate) displacement: Vec<f64>,
    pub(crate) joints: Vec<f64>,
}

/// What strains the body, less its loads and supports.
fn of_joints(own: &BodySolution, loads: &[f64]) -> Vec<f64> {
    let given = loads.iter().zip(&own.solution.reaction);
    let each = own.inner.iter().zip(given);
    each.map(|(all, (load, held))| all - load - held).collect()
}

impl Stood<'_> {
    /// The forces of the joints on the nodes of body `b`.
    pub(crate) fn on_joints(&self, b: usize) -> Result<Vec<f64>, AnalysisError> {
        let own = &self.solved.bodies[b];
        let loads = kangal_fe::load_vector(&own.mesh, &self.model.bodies[b].problem);
        Ok(of_joints(own, &loads.map_err(solve_error)?))
    }

    /// The mesh of body `b` with the gaps of its joints closed.
    pub(crate) fn mesh(&self, b: usize) -> &Mesh {
        &self.solved.bodies[b].mesh
    }

    pub(crate) fn displacement(&self, b: usize) -> &[f64] {
        &self.solved.bodies[b].solution.displacement
    }

    /// What comes of `forces` alone, three values for each node of each body.
    pub(crate) fn under(
        &self,
        forces: &[Vec<f64>],
        watch: &Watch,
    ) -> Result<Vec<Carried>, AnalysisError> {
        let mut own = self.model.clone();
        for (body, forces) in own.bodies.iter_mut().zip(forces) {
            let each = (0u32..).zip(forces.chunks_exact(3));
            let each = each.filter(|(_, f)| f.iter().any(|v| *v != 0.0));
            let one = |(node, f): (u32, &[f64])| Nodal::Nodal {
                node,
                force: [f[0], f[1], f[2]],
            };
            body.problem.loads = each.map(one).collect();
            // Its warmth is among the loads that are taken away.
            let cold = body
                .problem
                .placed
                .as_ref()
                .map(|p| Arc::new(p.unstrained()));
            body.problem.placed = cold;
        }
        for p in &mut own.points {
            (p.force, p.moment) = ([0.0; 3], [0.0; 3]);
        }
        own.bolts.iter_mut().for_each(|b| b.preload = None);
        let solved = solve(&own, watch)?;
        let each = solved.bodies.into_iter().zip(forces);
        let one = |(b, forces): (BodySolution, &Vec<f64>)| Carried {
            joints: of_joints(&b, forces),
            displacement: b.solution.displacement,
        };
        Ok(each.map(one).collect())
    }

    /// The stresses at the nodes of body `b`.
    pub(crate) fn stresses(&self, b: usize, watch: &Watch) -> Result<Vec<[f64; 6]>, AnalysisError> {
        let (own, case) = (&self.solved.bodies[b], &self.bodies[b]);
        let problem = &self.model.bodies[b].problem;
        let free = crate::loads::free_strain(&case.loads);
        crate::compute::stresses(&own.mesh, problem, &own.solution, free, &watch.stopped)
    }
}
