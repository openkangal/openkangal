// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a result of a static case changes (docs/design/adjoint.md, "Static"
//! and "Heat into static"): one more solution with the factor of the case,
//! and for temperatures that a heat case gives one more of that.

use super::acting::{acting, forces, held_back};
use super::heat::{HeatedBy, Warm};
use super::told::{self, Followed, Region, Told};
use super::{add_all, node_at, on_faces, refuse};
use crate::compute::{
    check, condition_error, solve_error, solve_options, start, stresses, unloaded,
};
use crate::loads::{free_strain, load};
use crate::supports::{hold, need_conditions, nodes};
use crate::{AnalysisError, Axes, Hold, Meshed, Restraint, Stage, StaticCase, Watch};
use glam::DVec3;
use kangal_fe::adjoint::{by_place, by_warming, Acting, State, Terms};
use kangal_fe::{FeError, Problem, Solution};
use kangal_field::{Mesh, Sensitivity};

fn of<'a>(
    mesh: &'a Mesh,
    elastic: &'a [[f64; 6]; 6],
    acting: &'a Acting,
    displacement: &'a [f64],
) -> State<'a> {
    State {
        mesh,
        elastic,
        round: None,
        acting,
        displacement,
    }
}

/// The nodes the restraints hold.
fn held_nodes(case: &StaticCase, mesh: &Mesh) -> Result<Vec<u32>, AnalysisError> {
    let mut held = Vec::new();
    for r in &case.restraints {
        for &face in &r.faces {
            held.extend_from_slice(nodes(mesh, face).map_err(solve_error)?);
        }
        held.extend(r.narrow_nodes(case.solid, mesh).map_err(solve_error)?);
    }
    Ok(held)
}

fn stress(
    case: &StaticCase,
    state: &State,
    problem: &Problem,
    warm: Option<&Warm>,
    region: Option<Region>,
    stopped: fn() -> bool,
) -> Result<Told, AnalysisError> {
    let (mesh, u) = (state.mesh, state.displacement);
    let free = free_strain(&case.loads);
    let at_nodes = match warm {
        Some(warm) => warm.strain.stresses(mesh, case.material, free, u)?,
        None => {
            let solution = Solution {
                displacement: u.to_vec(),
                reaction: Vec::new(),
            };
            stresses(mesh, problem, &solution, free, &stopped)?
        }
    };
    let von_mises: Vec<f64> = at_nodes.iter().map(kangal_fe::von_mises).collect();
    told::stress(state, &von_mises, region, &held_nodes(case, mesh)?, stopped)
}

/// Do the directions `r` holds follow from where a point is?
fn turns(r: &Restraint) -> bool {
    matches!(
        r.hold,
        Hold::Slide
            | Hold::Directions {
                axes: Axes::Around { .. },
                ..
            }
    )
}

/// How a result changes with the place of every node of the mesh.
pub(super) struct ByNode {
    pub(super) value: f64,
    /// The smooth number that was followed: a mean near the largest stress, else
    /// the value. `change` is that of this one times `value / smooth`.
    pub(super) smooth: f64,
    pub(super) change: Vec<[f64; 3]>,
    /// The nodes that stand for the place looked at.
    pub(super) still: Vec<u32>,
    pub(super) frozen: Vec<String>,
    pub(super) remarks: Vec<String>,
}

/// The faces the restraints of `case` stand on.
pub(super) fn held_faces(case: &StaticCase) -> Vec<u32> {
    let all = case.restraints.iter();
    all.flat_map(|r| r.faces.iter().map(|f| *f as u32))
        .collect()
}

/// Follows a result of `case` on its mesh; with `heat` it is as warm as that
/// makes it, and what the shape changes of the temperatures counts too. The
/// pieces are of body 0; the faces of the restraints do not move.
pub fn follow(
    meshed: &Meshed,
    case: &StaticCase,
    heat: Option<HeatedBy>,
    what: Followed,
    watch: &mut Watch,
) -> Result<Sensitivity, AnalysisError> {
    let own = by_nodes(meshed, case, heat, what, watch)?;
    let held = held_faces(case);
    Ok(Sensitivity {
        value: own.value,
        unit: what.unit(),
        frozen: own.frozen,
        remarks: own.remarks,
        ..on_faces(&meshed.mesh, own.change, held, &own.still, watch.stopped)?
    })
}

/// [`follow`], node by node.
pub(super) fn by_nodes(
    meshed: &Meshed,
    case: &StaticCase,
    heat: Option<HeatedBy>,
    what: Followed,
    watch: &mut Watch,
) -> Result<ByNode, AnalysisError> {
    check(case)?;
    if need_conditions(&case.restraints) {
        return Err(refuse(
            "a restraint is elastic, only presses or moves its faces: how that changes with \
             the shape is not computed yet",
        ));
    }
    let mesh: &Mesh = &meshed.mesh;
    let mut acting = acting(case, mesh)?;
    let forces = forces(case, mesh)?;
    if what == Followed::Compliance && forces.iter().all(|f| *f == 0.0) {
        return Err(refuse("no force acts, so none does any work"));
    }
    if matches!(what, Followed::LoadFactor(_)) && heat.is_some() {
        return Err(refuse(
            "the warmth differs from place to place and presses the part differently when the \
             shape changes: that is not computed yet for the load factor of buckling",
        ));
    }
    start(watch, Stage::Solve)?;
    let warm = heat.map(|h| Warm::of(h, meshed, watch)).transpose()?;
    let mut problem = unloaded(case.material);
    load(&case.loads, mesh, &mut problem).map_err(condition_error)?;
    if let Some(warm) = &warm {
        let more = warm.strain.forces(mesh, case.material)?;
        problem.loads.extend(more.to_loads());
        let strain = warm.strain.strain.iter();
        acting.warming.at_nodes = strain.map(|e| e * held_back(case)).collect();
    }
    hold(case.solid, &case.restraints, mesh, &mut problem).map_err(solve_error)?;
    let elastic = problem.material.d_matrix();
    let stopped = watch.stopped;
    let mut found = None;
    let all_forces = kangal_fe::load_vector(mesh, &problem).map_err(solve_error)?;
    let mut look = |u: &[f64]| {
        let own = match what {
            Followed::Stress => stress(
                case,
                &of(mesh, &elastic, &acting, u),
                &problem,
                warm.as_ref(),
                None,
                stopped,
            ),
            Followed::StressNear { at, radius } => {
                let region = Some(Region { at, radius });
                stress(
                    case,
                    &of(mesh, &elastic, &acting, u),
                    &problem,
                    warm.as_ref(),
                    region,
                    stopped,
                )
            }
            Followed::Displacement(at) => told::displacement(mesh, at, u),
            Followed::Compliance => Ok(Told {
                value: forces.iter().zip(u).map(|(f, u)| f * u).sum(),
                by_motion: forces.clone(),
                ..Told::default()
            }),
            Followed::Reaction { at, way } => {
                let place = (at, way);
                told::reaction(
                    &of(mesh, &elastic, &acting, u),
                    &case.restraints,
                    &all_forces,
                    place,
                    stopped,
                )
            }
            Followed::LoadFactor(number) => {
                let uneven = warm.as_ref().map(|w| w.strain.strain.clone());
                let warmth = (free_strain(&case.loads), uneven.unwrap_or_default());
                let options = solve_options(&stopped);
                told::factor(
                    &of(mesh, &elastic, &acting, u),
                    &problem,
                    warmth,
                    number,
                    &options,
                )
            }
        };
        let own = found.insert(own);
        match own {
            Ok(own) => Ok(std::mem::take(&mut own.by_motion)),
            // Said below in its own words.
            Err(_) => Err(FeError::BadReference),
        }
    };
    let options = solve_options(&stopped);
    let solved = kangal_fe::solve_and(mesh, &problem, &options, &mut look);
    let mut found = match found {
        Some(found) => found?,
        None => return Err(solved.err().map_or(AnalysisError::Stopped, solve_error)),
    };
    let leans = |l: &crate::Load| {
        use crate::Action::{Liquid, NormalForce, Pressure, Spin};
        matches!(
            l.action,
            Liquid { .. } | NormalForce(_) | Pressure(_) | Spin { .. }
        )
    };
    if matches!(what, Followed::LoadFactor(_)) && case.loads.iter().any(leans) {
        found.remarks.push(
            "Here a pressure keeps its direction and what turns is not pulled further out where \
             it moves; the buckling study counts both, so its factor may be lower and may change \
             in another measure."
                .into(),
        );
    }
    let (solution, adjoint) = solved.map_err(solve_error)?;
    start(watch, Stage::Stress)?;
    let state = of(mesh, &elastic, &acting, &solution.displacement);
    let terms = |w: &[f64], terms| by_place(&state, w, terms, &stopped).map_err(condition_error);
    let adjoint: Vec<f64> = match found.with.is_empty() {
        true => adjoint,
        // The work of what holds the part, not of what is left over.
        false => adjoint
            .iter()
            .zip(&found.with)
            .map(|(a, w)| -a - w)
            .collect(),
    };
    let mut change = terms(&adjoint, Terms::Balance)?;
    add_all(&mut change, &found.by_place);
    if what == Followed::Compliance {
        add_all(&mut change, &terms(&solution.displacement, Terms::Work)?);
    }
    if let Some(warm) = &warm {
        let by_warming = by_warming(&state, &adjoint, &stopped).map_err(condition_error)?;
        let by_strain: Vec<f64> = by_warming.iter().map(|v| v * held_back(case)).collect();
        add_all(&mut change, &warm.by_place(&by_strain, stopped)?);
        found.remarks.push(
            "The temperatures were computed again on the mesh of this study, so that they change \
             with the shape too."
                .into(),
        );
    }
    let mut still = Vec::new();
    if let Followed::Displacement(at) = what {
        let size = |n| DVec3::from_slice(&solution.displacement[3 * n..3 * n + 3]).length();
        still.push(node_at(mesh, at, size)? as u32);
    }
    let mut frozen = Vec::new();
    if case.restraints.iter().any(turns) {
        frozen.push("the directions in which the restraints hold, where the face is round.".into());
    }
    Ok(ByNode {
        value: found.value,
        smooth: found.mean.unwrap_or(found.value),
        change,
        still,
        frozen,
        remarks: found.remarks,
    })
}
