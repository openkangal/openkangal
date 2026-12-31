// SPDX-License-Identifier: AGPL-3.0-or-later
//! The loads of a structure as forces on the nodes of its bodies. What a
//! load does to faces of one body is worked out by the code of the single
//! body; faces of several bodies are laid into one mesh for it first
//! (docs/design/analysis-bodies.md).

use super::check::{density, heated, refuse};
use super::loose::by_body;
use super::warmed::Warmed;
use super::{edges, masses, BodyFace, EdgeLoad, Load, PointForce, Structure};
use crate::compute::{condition_error, solve_error, unloaded};
use crate::loads::{free_strain, load};
use crate::refine::error_of;
use crate::supports::set;
use crate::{Action, AnalysisError, Material};
use glam::DVec3;
use kangal_fe::conditions::{traction, LoadVector};
use kangal_fe::error::ErrorEstimate;
use kangal_field::{ElementBlock, FieldKind, LoadMap, Mesh};
use std::sync::Arc;

/// What acts on one body.
#[derive(Clone, Debug)]
pub(super) struct BodyLoad {
    /// Three forces per node.
    pub forces: Vec<f64>,
    /// The part of the forces that stands for the body's warming.
    pub heat: Option<LoadVector>,
    /// The loads of its mass and its warming, for the stresses.
    pub of_body: Vec<crate::Load>,
    /// The strain it wants to take where it is not equally warm, and the
    /// forces of all its warming.
    pub warmed: Option<(Warmed, LoadVector)>,
}

impl BodyLoad {
    /// The strain the warm body wants to take.
    pub fn free_strain(&self) -> f64 {
        free_strain(&self.of_body)
    }

    /// The estimated error of the displacements `u` of a body of `material`.
    pub fn error(
        &self,
        material: Material,
        mesh: &Mesh,
        u: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Option<ErrorEstimate> {
        match &self.warmed {
            Some((w, _)) => w.error(mesh, material, self.free_strain(), u, stopped),
            None => error_of(material, &self.of_body, mesh, u, stopped),
        }
    }
}

impl BodyLoad {
    /// Adds the strains given at the nodes of body `b`.
    fn warm(
        &mut self,
        structure: &Structure,
        b: usize,
        mesh: &Mesh,
        loads: &[Load],
    ) -> Result<(), AnalysisError> {
        let given = loads.iter().filter_map(|l| match l {
            Load::Warmed { strain } => Some(&strain[b]),
            _ => None,
        });
        let mut strain = vec![0.0; mesh.nodes.len()];
        let mut any = false;
        for more in given {
            if more.len() != strain.len() {
                return Err(refuse(format!(
                    "{}: its temperatures belong to another mesh",
                    structure.bodies[b].name
                )));
            }
            strain.iter_mut().zip(more).for_each(|(a, b)| *a += b);
            any = true;
        }
        if !any {
            return Ok(());
        }
        let warmed = Warmed { strain };
        let mut heat = warmed.forces(mesh, structure.bodies[b].material)?;
        (self.forces.iter_mut().zip(heat.values())).for_each(|(a, b)| *a += b);
        if let Some(even) = &self.heat {
            heat.add(even, 1.0).map_err(condition_error)?;
        }
        self.warmed = Some((warmed, heat));
        Ok(())
    }
}

/// The strain given at the nodes of body `b`, all loads together; empty when
/// it is warm evenly.
pub(super) fn uneven_strain(loads: &[Load], b: usize) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for l in loads {
        if let Load::Warmed { strain } = l {
            out.resize(strain[b].len(), 0.0);
            out.iter_mut().zip(&strain[b]).for_each(|(a, e)| *a += e);
        }
    }
    out
}

/// Is some body warmer in one place than in another?
pub(super) fn is_warmed(loads: &[Load]) -> bool {
    loads.iter().any(|l| matches!(l, Load::Warmed { .. }))
}

/// Does some load differ from node to node, so that not even one body can be
/// computed as a case of a single part?
pub(super) fn is_by_nodes(loads: &[Load]) -> bool {
    let by_nodes = |l: &Load| {
        matches!(
            l,
            Load::Points { .. }
                | Load::Pressed(_)
                | Load::Room(_)
                | Load::Spread(_)
                | Load::Edges(_)
                | Load::Opened { .. }
                | Load::Carried { .. }
        )
    };
    is_warmed(loads) || loads.iter().any(by_nodes)
}

impl Load {
    /// `part` (0 or more) of it, whose effect is so many times as large. The
    /// warming and the push another study found stay as they are.
    #[must_use]
    pub fn times(&self, part: f64) -> Load {
        match self {
            Load::Faces { action, faces } => Load::Faces {
                action: action.times(part),
                faces: faces.clone(),
            },
            Load::Gravity { pull } => Load::Gravity { pull: *pull * part },
            Load::Spread(s) => Load::Spread(Arc::new(s.times(part))),
            Load::Edges(e) => Load::Edges(EdgeLoad {
                force: e.force * part,
                moment: e.moment * part,
                ..e.clone()
            }),
            Load::Opened {
                body,
                pressure,
                sides,
            } => Load::Opened {
                body: *body,
                pressure: pressure * part,
                sides: sides.clone(),
            },
            other => other.clone(),
        }
    }
}

/// The loads on each body.
pub(super) fn body_loads(
    structure: &Structure,
    meshes: &[Mesh],
    loads: &[Load],
) -> Result<Vec<BodyLoad>, AnalysisError> {
    let mut out = Vec::with_capacity(meshes.len());
    for (b, mesh) in meshes.iter().enumerate() {
        let of_body = of_body(structure, b, loads)?;
        let (forces, heat) = nodal(structure, b, mesh, &of_body)?;
        let mut own = BodyLoad {
            forces,
            heat,
            of_body,
            warmed: None,
        };
        own.warm(structure, b, mesh, loads)?;
        out.push(own);
    }
    for l in loads {
        match l {
            Load::Faces { action, faces } => {
                on_faces(structure, meshes, *action, faces, &mut out)?;
            }
            Load::Pressed(pressed) => {
                for (own, more) in out.iter_mut().zip(pressed.forces(meshes)?) {
                    let both = own.forces.iter_mut().zip(more.values());
                    both.for_each(|(a, b)| *a += b);
                }
            }
            Load::Room(room) => {
                return Err(refuse(format!(
                    "{}: only a nonlinear case and a blow know closed rooms",
                    room.name
                )))
            }
            Load::Spread(spread) => {
                for (own, more) in out.iter_mut().zip(spread.forces(meshes)?) {
                    let both = own.forces.iter_mut().zip(more.values());
                    both.for_each(|(a, b)| *a += b);
                }
            }
            Load::Edges(on) => edges::add(structure, meshes, on, &mut out)?,
            Load::Opened {
                body,
                pressure,
                sides,
            } => {
                let own = traction(&meshes[*body], sides, |p| p.normal.map(|n| -pressure * n));
                let own = own.map_err(condition_error)?;
                let to = out[*body].forces.iter_mut();
                to.zip(own.values()).for_each(|(a, b)| *a += b);
            }
            _ => {}
        }
        masses::add_pulls(structure, meshes, l, &mut out)?;
        if let Load::Points { body, forces } = l {
            let own = at_points(&structure.bodies[*body].name, &meshes[*body], forces)?;
            let to = out[*body].forces.iter_mut();
            to.zip(own).for_each(|(a, b)| *a += b);
        }
    }
    Ok(out)
}

/// The loads of the mass and the warming of body `b`.
pub(super) fn of_body(
    structure: &Structure,
    b: usize,
    loads: &[Load],
) -> Result<Vec<crate::Load>, AnalysisError> {
    let body = &structure.bodies[b];
    let mut out = Vec::new();
    for l in loads {
        let action = match *l {
            Load::Faces { .. }
            | Load::Warmed { .. }
            | Load::Points { .. }
            | Load::Pressed(_)
            | Load::Spread(_)
            | Load::Edges(_)
            | Load::Opened { .. }
            | Load::Carried { .. }
            | Load::Room(_) => continue,
            Load::Gravity { pull } => Action::Gravity {
                pull,
                density: density(body, "its weight")?,
            },
            Load::Spin {
                point,
                direction,
                speed,
                spin_up,
            } => Action::Spin {
                point,
                direction,
                speed,
                spin_up,
                density: density(body, "the load of its turning")?,
            },
            Load::Turning {
                ref bodies,
                point,
                direction,
                speed,
            } => {
                if !bodies.contains(&b) {
                    continue;
                }
                Action::Spin {
                    point,
                    direction,
                    speed,
                    spin_up: 0.0,
                    density: density(body, "the load of its turning")?,
                }
            }
            Load::Heat { rise, ref bodies } => {
                if !heated(structure, bodies).contains(&b) {
                    continue;
                }
                let expansion = body.expansion.unwrap_or(0.0);
                Action::Heat { rise, expansion }
            }
        };
        let faces = Vec::new();
        out.push(crate::Load { action, faces });
    }
    Ok(out)
}

/// The forces of `loads` on the nodes of `mesh`, made of the material of
/// body `b`.
fn nodal(
    structure: &Structure,
    b: usize,
    mesh: &Mesh,
    loads: &[crate::Load],
) -> Result<(Vec<f64>, Option<LoadVector>), AnalysisError> {
    let mut problem = unloaded(structure.bodies[b].material);
    let heat = load(loads, mesh, &mut problem).map_err(condition_error)?;
    let forces = kangal_fe::load_vector(mesh, &problem).map_err(solve_error)?;
    Ok((forces, heat))
}

/// A place this part of the size of the body off its mesh still counts as on
/// it: both follow round faces with straight pieces.
const BESIDE: f64 = 0.02;

/// The `forces` on the nodes of `mesh`, their sum kept.
fn at_points(name: &str, mesh: &Mesh, forces: &[PointForce]) -> Result<Vec<f64>, AnalysisError> {
    let nodes = || mesh.nodes.iter().map(|p| DVec3::from(*p));
    let lo = nodes().fold(DVec3::INFINITY, DVec3::min);
    let hi = nodes().fold(DVec3::NEG_INFINITY, DVec3::max);
    let at: Vec<[f64; 3]> = forces.iter().map(|f| f.at.to_array()).collect();
    let all: Vec<f64> = forces.iter().flat_map(|f| f.force.to_array()).collect();
    let map = LoadMap::new(&at, mesh, BESIDE * lo.distance(hi));
    let mapped = map.and_then(|m| m.apply(FieldKind::Vector, &all)?.complete());
    mapped.map_err(|e| refuse(format!("{name}: the forces do not lie on it ({e})")))
}

fn on_faces(
    structure: &Structure,
    meshes: &[Mesh],
    action: Action,
    faces: &[BodyFace],
    out: &mut [BodyLoad],
) -> Result<(), AnalysisError> {
    let parts = by_body(faces);
    let add = |to: &mut [f64], more: &[f64]| to.iter_mut().zip(more).for_each(|(a, b)| *a += b);
    if let [(b, faces)] = parts.as_slice() {
        let faces = faces.clone();
        let own = [crate::Load { action, faces }];
        let (forces, _) = nodal(structure, *b, &meshes[*b], &own)?;
        add(&mut out[*b].forces, &forces);
        return Ok(());
    }
    let (mesh, count) = together(meshes, &parts);
    let faces = (0..count).collect();
    let (forces, _) = nodal(
        structure,
        parts[0].0,
        &mesh,
        &[crate::Load { action, faces }],
    )?;
    let mut rest = forces.as_slice();
    for (b, _) in &parts {
        let (own, others) = rest.split_at(3 * meshes[*b].nodes.len());
        add(&mut out[*b].forces, own);
        rest = others;
    }
    Ok(())
}

/// The meshes of `parts` as one, with their faces numbered anew from 0, and
/// how many there are. Each body keeps blocks of its own.
fn together(meshes: &[Mesh], parts: &[(usize, Vec<usize>)]) -> (Mesh, usize) {
    let mut out = Mesh::default();
    let mut count = 0;
    for (b, faces) in parts {
        let mesh = &meshes[*b];
        let (nodes, elements) = (out.nodes.len() as u32, out.element_count() as u32);
        out.nodes.extend(&mesh.nodes);
        out.blocks
            .extend(mesh.blocks.iter().map(|own| ElementBlock {
                ty: own.ty,
                conn: own.conn.iter().map(|n| n + nodes).collect(),
            }));
        for face in faces {
            let sides = mesh.side_sets.get(&set(*face)).into_iter().flatten();
            let sides = sides.map(|(e, f)| (e + elements, *f)).collect();
            out.side_sets.insert(set(count), sides);
            count += 1;
        }
    }
    (out, count)
}
