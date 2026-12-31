// SPDX-License-Identifier: AGPL-3.0-or-later
//! The restraints of a case on the nodes of its mesh
//! (docs/design/analysis-options.md, "Restraints").
//!
//! Whatever only blocks directions goes into the usual equations, which
//! also have an iterative solution for large meshes. Elastic supports, and
//! displacements enforced along directions of their own, need the general
//! conditions of `kangal-fe`.

use crate::narrow::stops;
use crate::{Axes, Hold, Restraint};
use glam::DVec3;
use kangal_fe::conditions::{AxisSystem, ConditionError, Rests, Springs, Supports};
use kangal_fe::{FeError, Problem};
use kangal_field::Mesh;
use kangal_geom::brep::{FaceId, Solid};

/// The set of a face in the mesh (`MeshOptions::face_names`' default).
pub(crate) fn set(face: FaceId) -> String {
    format!("face:{face}")
}

/// The face `set` is of, when it is one of a face.
pub(crate) fn face_of_set(set: &str) -> Option<FaceId> {
    set.strip_prefix("face:")?.parse().ok()
}

/// The nodes on `face`.
pub(crate) fn nodes(mesh: &Mesh, face: FaceId) -> Result<&[u32], FeError> {
    let name = set(face);
    match mesh.node_sets.get(&name) {
        Some(nodes) => Ok(nodes),
        None => Err(FeError::UnknownSet(name)),
    }
}

impl Axes {
    /// The three directions at `p`; `None` on the axis of a cylinder, where
    /// radial and tangential have no meaning.
    pub(crate) fn at(&self, p: DVec3) -> Option<[DVec3; 3]> {
        match *self {
            Axes::Part => Some(DVec3::AXES),
            Axes::Turned(axes) => Some(axes),
            Axes::Around { point, direction } => {
                let axis = direction.try_normalize()?;
                let arm = p - point;
                let radial = (arm - axis * arm.dot(axis)).try_normalize()?;
                Some([radial, axis.cross(radial), axis])
            }
        }
    }

    /// The directions held at `p` when `held` are: on the axis of a
    /// cylinder any two square to it stand for radial and tangential.
    pub(crate) fn held_at(&self, p: DVec3, held: [bool; 3]) -> Vec<DVec3> {
        let axes = self.at(p).or_else(|| match *self {
            Axes::Around { direction, .. } if held[0] == held[1] => {
                let axis = direction.try_normalize()?;
                let u = axis.any_orthonormal_vector();
                Some([u, axis.cross(u), axis])
            }
            _ => None,
        });
        let axes = axes.into_iter().flatten().zip(held);
        axes.filter(|a| a.1).map(|a| a.0).collect()
    }

    pub(crate) fn is_usable(&self) -> bool {
        match *self {
            Axes::Part => true,
            Axes::Turned(axes) => {
                let square = |a: usize, b: usize| axes[a].dot(axes[b]).abs() < 1e-6;
                let unit = |a: &DVec3| (a.length() - 1.0).abs() < 1e-6;
                axes.iter().all(unit) && square(0, 1) && square(1, 2) && square(0, 2)
            }
            Axes::Around { point, direction } => {
                point.is_finite() && direction.try_normalize().is_some()
            }
        }
    }

    fn system(&self) -> Result<AxisSystem, ConditionError> {
        match *self {
            Axes::Part => Ok(AxisSystem::GLOBAL),
            Axes::Turned([x, y, _]) => AxisSystem::cartesian(x.into(), y.into()),
            Axes::Around { point, direction } => Ok(AxisSystem::Cylindrical(
                kangal_fe::conditions::Axis::new(point.into(), direction.into())?,
            )),
        }
    }
}

impl Hold {
    /// The displacement asked for along each direction it holds.
    pub(crate) fn held(&self) -> [bool; 3] {
        match self {
            Hold::Directions { values, .. } => values.map(|v| v.is_some()),
            Hold::Clamp | Hold::Carried => [true; 3],
            Hold::Slide | Hold::Elastic { .. } | Hold::Resting { .. } => [false; 3],
        }
    }

    /// Does it move its faces?
    pub(crate) fn moves(&self) -> bool {
        match self {
            Hold::Directions { values, .. } => values.iter().flatten().any(|v| *v != 0.0),
            Hold::Carried => true,
            _ => false,
        }
    }
}

impl Restraint {
    /// The nodes of its edges and corners, each once.
    pub(crate) fn narrow_nodes(&self, solid: &Solid, mesh: &Mesh) -> Result<Vec<u32>, FeError> {
        let mut out = Vec::new();
        for narrow in &self.narrow {
            out.extend(narrow.nodes(solid, mesh)?);
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }
}

/// Do the restraints of `case` need the general conditions?
pub(crate) fn need_conditions(restraints: &[Restraint]) -> bool {
    let simple = |r: &Restraint| match r.hold {
        Hold::Clamp => true,
        Hold::Elastic { .. } | Hold::Resting { .. } | Hold::Carried => false,
        Hold::Slide | Hold::Directions { .. } => !r.hold.moves(),
    };
    !restraints.iter().all(simple)
}

/// Blocks the nodes of the restraints' faces in `out`. A displacement asked
/// for counts as none: a vibration moves about the state it leaves.
pub(crate) fn hold(
    solid: &Solid,
    restraints: &[Restraint],
    mesh: &Mesh,
    out: &mut Problem,
) -> Result<(), FeError> {
    for r in restraints {
        for &face in &r.faces {
            match r.hold {
                Hold::Clamp | Hold::Carried => {
                    out.restrain_set(mesh, &set(face), [true; 3], 0.0)?;
                }
                Hold::Slide => {
                    for (n, normal) in normals(solid, face, mesh)? {
                        out.slides.push((n, normal.into()));
                    }
                }
                Hold::Directions { axes, .. } => {
                    for &n in nodes(mesh, face)? {
                        let p = DVec3::from(mesh.nodes[n as usize]);
                        let held = axes.held_at(p, r.hold.held());
                        out.slides.extend(held.into_iter().map(|d| (n, d.into())));
                    }
                }
                Hold::Elastic { .. } | Hold::Resting { .. } => return Err(FeError::ElasticSupport),
            }
        }
        for n in r.narrow_nodes(solid, mesh)? {
            let held = stops(r.hold, DVec3::from(mesh.nodes[n as usize]));
            out.slides.extend(held.into_iter().map(|d| (n, d.into())));
        }
    }
    Ok(())
}

/// The nodes of `face` with the exact normal of its surface at each.
pub(crate) fn normals(
    solid: &Solid,
    face: FaceId,
    mesh: &Mesh,
) -> Result<Vec<(u32, DVec3)>, FeError> {
    let f = &solid.faces[face];
    let normal = |&n: &u32| {
        let p = DVec3::from(mesh.nodes[n as usize]);
        (n, f.normal(f.surface.project(p)))
    };
    Ok(nodes(mesh, face)?.iter().map(normal).collect())
}

/// Where [`support`] puts what holds a body.
pub(crate) struct Into<'a> {
    pub supports: &'a mut Supports,
    pub springs: &'a mut Springs,
    pub rests: &'a mut Rests,
}

/// How much firmer than an element of the part something is that does not
/// give way: it sinks in by a hundredth of what the element does.
const FIRM: f64 = 100.0;

/// The stiffness per area of a rigid support under `sides` of a part with
/// Young's modulus `young`.
fn firm(mesh: &Mesh, sides: &[(u32, u8)], young: f64) -> Result<f64, ConditionError> {
    let one = kangal_fe::conditions::pressure(mesh, sides, |_| 1.0)?;
    let area = one.magnitude();
    let size = (area / sides.len().max(1) as f64).sqrt();
    Ok(FIRM * young / size)
}

/// Puts `restraints` of a part with Young's modulus `young` into `to`.
pub(crate) fn support(
    solid: &Solid,
    restraints: &[Restraint],
    mesh: &Mesh,
    young: f64,
    to: Into,
) -> Result<(), ConditionError> {
    let Into {
        supports,
        springs,
        rests,
    } = to;
    for r in restraints {
        for &face in &r.faces {
            match r.hold {
                Hold::Clamp => supports.clamp(mesh, nodes(mesh, face)?)?,
                Hold::Slide => {
                    for (n, normal) in normals(solid, face, mesh)? {
                        supports.hold(n, normal.into(), 0.0)?;
                    }
                }
                Hold::Directions { axes, values } => {
                    let system = axes.system()?;
                    let nodes = nodes(mesh, face)?;
                    supports.enforce(mesh, nodes, &system, values)?;
                }
                Hold::Elastic { .. } => bed(r.hold, face, mesh, springs)?,
                Hold::Resting { across, along } => {
                    let sides = sides(mesh, face)?;
                    let across = match across {
                        Some(given) => given,
                        None => firm(mesh, sides, young)?,
                    };
                    rests.foundation(mesh, sides, across, along)?;
                }
                // The structure that knows the motions puts them there itself.
                Hold::Carried => {
                    return Err(ConditionError::BadValue(
                        "a face that moves as in another study, which only a static study knows,",
                    ))
                }
            }
        }
        let narrow = r.narrow_nodes(solid, mesh)?;
        match r.hold {
            _ if narrow.is_empty() => {}
            Hold::Clamp => supports.clamp(mesh, &narrow)?,
            Hold::Directions { axes, values } => {
                supports.enforce(mesh, &narrow, &axes.system()?, values)?;
            }
            // Refused before (`narrow::check`).
            Hold::Slide | Hold::Elastic { .. } | Hold::Resting { .. } | Hold::Carried => {}
        }
    }
    Ok(())
}

/// Puts the bed that `hold` is, if it is one, under `face`.
pub(crate) fn bed(
    hold: Hold,
    face: FaceId,
    mesh: &Mesh,
    springs: &mut Springs,
) -> Result<(), ConditionError> {
    if let Hold::Elastic { across, along } = hold {
        springs.foundation(mesh, sides(mesh, face)?, across, along)?;
    }
    Ok(())
}

/// The element faces on `face`.
pub(crate) fn sides(mesh: &Mesh, face: FaceId) -> Result<&[(u32, u8)], FeError> {
    let name = set(face);
    match mesh.side_sets.get(&name) {
        Some(sides) => Ok(sides),
        None => Err(FeError::UnknownSet(name)),
    }
}
