// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that stay solids beside walls and bars: their elements, what holds
//! them and the forces on their nodes.

use super::SolidPart;
use crate::compute::{check_hold, check_material, condition_error, solve_error, unloaded};
use crate::frequency::TONNE_PER_MM3;
use crate::loads::{free_strain, load};
use crate::structure::leaning::{mean, under};
use crate::supports::{nodes, normals, set};
use crate::thin::answers::{Before, Held};
use crate::{Action, AnalysisError, Hold, Load, Restraint};
use glam::{DMat3, DVec3};
use kangal_field::Mesh;
use kangal_geom::brep::FaceId;
use kangal_shell::{Link, Load as Own, Model, Place, Rail, Solid, SolidPressure, Spring};

/// Puts a solid into the model; true when it is warm.
pub(in crate::thin) fn add(
    model: &mut Model,
    loads: &mut Vec<Own>,
    held: &mut [Vec<Held>],
    part: &SolidPart,
) -> Result<bool, AnalysisError> {
    check_material(part.material)?;
    let mesh: &Mesh = &part.mesh.mesh;
    let body = model.solids.len() as u32;
    let free = free_strain(&part.loads);
    model.solids.push(Solid {
        mesh: mesh.clone(),
        material: unloaded(part.material).material,
        density: part.density * TONNE_PER_MM3,
        free,
    });
    for (r, held) in part.restraints.iter().zip(held) {
        held.push(hold(model, part, r, body)?);
    }
    if !part.loads.iter().all(|l| l.action.is_usable()) {
        return Err(AnalysisError::BadInput("the value of a load"));
    }
    // What heat asks for goes in as the free strain above.
    let is_force = |l: &&Load| !matches!(l.action, Action::Heat { .. });
    let own: Vec<Load> = part.loads.iter().filter(is_force).cloned().collect();
    let mut problem = unloaded(part.material);
    load(&own, mesh, &mut problem).map_err(condition_error)?;
    let forces = kangal_fe::load_vector(mesh, &problem).map_err(solve_error)?;
    for (node, force) in (0u32..).zip(forces.chunks_exact(3).map(DVec3::from_slice)) {
        if force != DVec3::ZERO {
            loads.push(Own::Force {
                place: Place::Solid { body, node },
                force,
                moment: DVec3::ZERO,
            });
        }
    }
    Ok(free != 0.0)
}

fn hold(
    model: &mut Model,
    part: &SolidPart,
    r: &Restraint,
    body: u32,
) -> Result<Held, AnalysisError> {
    if !r.narrow.is_empty() {
        return Err(AnalysisError::Condition(
            "beside walls and bars a solid is held at its faces, not at an edge or a corner".into(),
        ));
    }
    check_hold(r.hold)?;
    let mesh: &Mesh = &part.mesh.mesh;
    let mut own = Held::default();
    let first = model.springs.len();
    for &face in &r.faces {
        if let Hold::Elastic { across, along } = r.hold {
            bed(model, part, face, body, [across, along])?;
            continue;
        }
        let slides = match r.hold {
            Hold::Slide => normals(part.solid, face, mesh).map_err(solve_error)?,
            _ => Vec::new(),
        };
        for (k, &node) in nodes(mesh, face).map_err(solve_error)?.iter().enumerate() {
            let place = Place::Solid { body, node };
            let x = DVec3::from(mesh.nodes[node as usize]);
            let ways: Vec<(DVec3, f64)> = match r.hold {
                Hold::Clamp => DVec3::AXES.map(|d| (d, 0.0)).to_vec(),
                Hold::Slide => vec![(slides[k].1, 0.0)],
                Hold::Directions { axes, values } => match axes.at(x) {
                    Some(own) => (own.into_iter().zip(values))
                        .filter_map(|(d, v)| Some((d, v?)))
                        .collect(),
                    None => (axes.held_at(x, r.hold.held()).into_iter())
                        .map(|d| (d, 0.0))
                        .collect(),
                },
                _ => {
                    return Err(AnalysisError::Condition(
                        "this kind of support is not there for a solid beside walls and bars"
                            .into(),
                    ))
                }
            };
            let before = Before::of(model);
            model
                .rails
                .extend(ways.into_iter().map(|(direction, value)| Rail {
                    place,
                    turn: false,
                    direction,
                    value,
                }));
            own.grip(model, before, place);
        }
    }
    own.springs = first..model.springs.len();
    Ok(own)
}

/// The pressures on a solid, which is number `body` in the model: they turn with
/// their faces when it buckles. Their forces are among the loads already.
pub(super) fn pressures(
    part: &SolidPart,
    body: usize,
) -> Result<Vec<SolidPressure>, AnalysisError> {
    let mesh: &Mesh = &part.mesh.mesh;
    let mut out = Vec::new();
    for load in &part.loads {
        let mut sides: Vec<(u32, u8)> = Vec::new();
        for face in &load.faces {
            let own = mesh.side_sets.get(&set(*face));
            sides.extend(own.ok_or(AnalysisError::BadInput("a face of a solid"))?);
        }
        let mut put = |of: &dyn Fn(DVec3) -> f64| {
            out.extend(sides.iter().map(|side| SolidPressure {
                body,
                side: *side,
                pressure: mean(mesh, *side, of).0,
            }));
        };
        match load.action {
            Action::Pressure(p) => put(&|_| p),
            Action::NormalForce(force) => {
                let area: f64 = sides.iter().map(|s| mean(mesh, *s, |_| 0.0).1).sum();
                put(&|_| force / area);
            }
            Action::Liquid {
                surface,
                down,
                density,
                pull,
            } => put(&under(surface, down, density * pull)),
            _ => {}
        }
    }
    Ok(out)
}

/// The triangles of `faces`, by the nodes of the mesh.
pub(in crate::thin) fn triangles(
    mesh: &Mesh,
    faces: &[FaceId],
) -> Result<Vec<[u32; 3]>, AnalysisError> {
    let mut out = Vec::new();
    for face in faces {
        let sides = mesh.side_sets.get(&set(*face));
        let sides = sides.ok_or(AnalysisError::BadInput("a face of a solid"))?;
        for (element, side) in sides {
            out.extend(mesh.face_triangles(*element as usize, *side as usize));
        }
    }
    Ok(out)
}

/// Springs under a face, one in the middle of each of its triangles.
fn bed(
    model: &mut Model,
    part: &SolidPart,
    face: FaceId,
    body: u32,
    [across, along]: [f64; 2],
) -> Result<(), AnalysisError> {
    let mesh: &Mesh = &part.mesh.mesh;
    for t in triangles(mesh, &[face])? {
        let [a, b, c] = t.map(|n| DVec3::from(mesh.nodes[n as usize]));
        let twice = (b - a).cross(c - a);
        let Some(n) = twice.try_normalize() else {
            continue;
        };
        let point = model.points.len() as u32;
        model.points.push((a + b + c) / 3.0);
        model.links.push(Link::Mean {
            point,
            of: t.map(|node| (Place::Solid { body, node }, 1.0)).to_vec(),
        });
        let square = DMat3::from_cols(n * n.x, n * n.y, n * n.z);
        model.springs.push(Spring {
            of: vec![(point, 1.0)],
            arm: DVec3::ZERO,
            stiffness: (square * (across - along) + DMat3::IDENTITY * along)
                * (0.5 * twice.length()),
        });
    }
    Ok(())
}
