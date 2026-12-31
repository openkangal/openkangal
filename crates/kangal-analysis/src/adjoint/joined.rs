// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several joined bodies (docs/design/adjoint.md, "Joined bodies"): each body
//! has its own terms, and one more solution of the whole structure goes
//! between them. The faces the joints stand on do not move; where the face beside
//! one does, its rim goes along it to another place of the other body.

use super::acting::{acting, forces};
use super::told::{self, Followed, Region, Told};
use super::{add_all, on_faces, refuse};
use crate::compute::{condition_error, start};
use crate::structure::{stood, Carried, Load, Stood, Structure};
use crate::{AnalysisError, Meshed, Stage, Watch};
use glam::DVec3;
use kangal_fe::adjoint::{along_joints, by_place, Acting, State, Terms};
use kangal_field::Sensitivity;

/// The body a place belongs to, or the one with the most of `size`.
fn body_at(of: &Stood, asked: Option<DVec3>, size: impl Fn(usize, usize) -> f64) -> usize {
    let mut best = (0, f64::NEG_INFINITY);
    for b in 0..of.bodies.len() {
        for (n, x) in of.mesh(b).nodes.iter().enumerate() {
            let own = match asked {
                Some(p) => -DVec3::from(*x).distance_squared(p),
                None => size(b, n),
            };
            if own > best.1 {
                best = (b, own);
            }
        }
    }
    best.0
}

struct Bodies<'a, 'b> {
    of: &'b Stood<'a>,
    acting: Vec<Acting>,
}

impl<'a, 'b> Bodies<'a, 'b> {
    fn new(of: &'b Stood<'a>) -> Result<Bodies<'a, 'b>, AnalysisError> {
        let all = 0..of.bodies.len();
        let one = |b: usize| {
            let mut own = acting(&of.bodies[b], of.mesh(b))?;
            own.warming.by_axes = of.laid[b].held;
            Ok(own)
        };
        let acting = all.map(one).collect::<Result<_, AnalysisError>>()?;
        Ok(Bodies { of, acting })
    }

    fn state(&self, b: usize) -> State<'_> {
        State {
            mesh: self.of.mesh(b),
            elastic: &self.of.laid[b].elastic,
            round: self.of.laid[b].round.as_ref(),
            acting: &self.acting[b],
            displacement: self.of.displacement(b),
        }
    }

    /// The body the result is of, with what it says.
    fn stress(
        &self,
        region: Option<Region>,
        watch: &Watch,
    ) -> Result<(usize, Told), AnalysisError> {
        let count = self.of.bodies.len();
        let each: Vec<Vec<f64>> = (0..count)
            .map(|b| {
                let own = self.of.stresses(b, watch)?;
                Ok(own.iter().map(kangal_fe::von_mises).collect())
            })
            .collect::<Result<_, AnalysisError>>()?;
        let asked = region.and_then(|r| r.at);
        let b = body_at(self.of, asked, |b, n| each[b][n]);
        // Where bodies are joined two stiffnesses meet: as at a support.
        let mesh = self.of.mesh(b);
        let mut held = Vec::new();
        for f in self.held(b) {
            let own = crate::supports::nodes(mesh, f as usize);
            held.extend_from_slice(own.map_err(crate::compute::solve_error)?);
        }
        let own = told::stress(&self.state(b), &each[b], region, &held, watch.stopped)?;
        Ok((b, own))
    }

    /// What the nodes of body `b` on faces that touch another body change by
    /// going along these.
    fn along(&self, b: usize, adjoint: &Carried) -> Result<Vec<[f64; 3]>, AnalysisError> {
        let mesh = self.of.mesh(b);
        let mut touching = self.of.touching[b].clone();
        touching.sort_unstable();
        touching.dedup();
        let mut sides = Vec::new();
        for f in touching {
            let own = crate::supports::sides(mesh, f as usize);
            sides.extend_from_slice(own.map_err(crate::compute::solve_error)?);
        }
        let joints = self.of.on_joints(b)?;
        let state = [self.of.displacement(b), &joints[..]];
        let adjoint = [&adjoint.displacement[..], &adjoint.joints[..]];
        along_joints(mesh, &sides, state, adjoint).map_err(condition_error)
    }

    /// The faces of body `b` that do not move.
    fn held(&self, b: usize) -> Vec<u32> {
        let mut out = super::statics::held_faces(&self.of.bodies[b]);
        out.extend(&self.of.joined[b]);
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// Follows a result of the bodies of `structure` under `loads`, on the meshes of
/// [`crate::structure::mesh_structure`]; also one body whose material has axes. The pieces name a body by its place in
/// the structure.
pub fn follow_joined(
    structure: &Structure,
    meshed: &[&Meshed],
    loads: &[Load],
    what: Followed,
    watch: &mut Watch,
) -> Result<Sensitivity, AnalysisError> {
    let has_axes = structure.bodies.iter().any(|b| b.by_place.is_some());
    let is_alone = matches!((meshed, &structure.joints[..]), ([_], [])) && !has_axes;
    if !is_alone && matches!(what, Followed::Reaction { .. } | Followed::LoadFactor(_)) {
        return Err(refuse(
            "the force of a support and the load factor of buckling are followed for one part by \
             itself only that is alike in all directions, not for joined bodies or axes of the \
             material",
        ));
    }
    start(watch, Stage::Solve)?;
    let of = stood(structure, meshed, loads, watch)?;
    if is_alone {
        return super::follow(meshed[0], &of.bodies[0], None, what, watch);
    }
    let bodies = Bodies::new(&of)?;
    let count = of.bodies.len();
    let mut sources: Vec<Vec<f64>> = (0..count)
        .map(|b| vec![0.0; of.displacement(b).len()])
        .collect();
    let mut out = Sensitivity {
        unit: what.unit(),
        remarks: of.notes.clone(),
        ..Sensitivity::default()
    };
    let mut partial: Vec<Vec<[f64; 3]>> = vec![Vec::new(); count];
    let mut still: Vec<Vec<u32>> = vec![Vec::new(); count];
    match what {
        Followed::Compliance => {
            for (b, source) in sources.iter_mut().enumerate() {
                *source = forces(&of.bodies[b], of.mesh(b))?;
                let work = source.iter().zip(of.displacement(b)).map(|(f, u)| f * u);
                out.value += work.sum::<f64>();
                let state = bodies.state(b);
                let own = by_place(&state, state.displacement, Terms::Work, &watch.stopped);
                partial[b] = own.map_err(condition_error)?;
            }
            if sources.iter().flatten().all(|f| *f == 0.0) {
                return Err(refuse("no force acts, so none does any work"));
            }
        }
        _ => {
            let (b, own) = match what {
                Followed::Displacement(at) => {
                    let size = |b: usize, n: usize| {
                        DVec3::from_slice(&of.displacement(b)[3 * n..][..3]).length()
                    };
                    let b = body_at(&of, at, size);
                    (b, told::displacement(of.mesh(b), at, of.displacement(b))?)
                }
                Followed::StressNear { at, radius } => {
                    bodies.stress(Some(Region { at, radius }), watch)?
                }
                _ => bodies.stress(None, watch)?,
            };
            if let Followed::Displacement(_) = what {
                let nodes = own.by_motion.chunks_exact(3);
                let n = nodes.into_iter().position(|v| v.iter().any(|v| *v != 0.0));
                still[b].extend(n.map(|n| n as u32));
            }
            out.value = own.value;
            out.remarks.extend(own.remarks);
            sources[b] = own.by_motion;
            partial[b] = own.by_place;
        }
    }
    let adjoint = of.under(&sources, watch)?;
    start(watch, Stage::Stress)?;
    for (b, adjoint) in adjoint.iter().enumerate() {
        let state = bodies.state(b);
        let own = by_place(
            &state,
            &adjoint.displacement,
            Terms::Balance,
            &watch.stopped,
        );
        let mut change = own.map_err(condition_error)?;
        add_all(&mut change, &partial[b]);
        add_all(&mut change, &bodies.along(b, adjoint)?);
        let on = on_faces(state.mesh, change, bodies.held(b), &still[b], watch.stopped)?;
        let body = b as u32;
        out.pieces.extend(on.pieces.into_iter().map(|mut p| {
            p.body = body;
            p
        }));
        out.raw.extend(on.raw);
        out.held.extend(on.held.into_iter().map(|(_, f)| (body, f)));
    }
    if !structure.joints.is_empty() {
        out.frozen.push(
            "the faces the bodies are joined at, with what touches and what each joint does there."
                .into(),
        );
    }
    if has_axes {
        out.frozen.push(
            "the axes of the material: they stay where they are in the part, and only what lies at \
             another place goes by those of that place."
                .into(),
        );
    }
    Ok(out)
}
