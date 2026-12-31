// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds and loads a structure of one body, told by places and not by
//! the nodes of its mesh: for an engine that works on a grid of its own
//! (docs/design/optimise-shape.md). The loads act as in a static case.

use super::check::{check, check_loads, refuse};
use super::loads::body_loads;
use super::masses::{refuse_any, Pull};
use super::one_body::is_one;
use super::{Floating, Load, MassPlace, Structure};
use crate::{AnalysisError, Axes, Hold, Meshed};
use glam::DVec3;
use kangal_field::Mesh;
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::surface::Surface;

/// A load on faces as forces at places near them.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedLoad {
    pub faces: Vec<FaceId>,
    /// Where and how much, N; together they have the resultant of the load.
    pub forces: Vec<(DVec3, DVec3)>,
}

/// All one load does: on faces, and to the material itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlacedAction {
    pub on: Vec<PlacedLoad>,
    /// How it accelerates the body; what this does depends on where the material
    /// is. The masses the body carries are in `on`.
    pub pull: Option<Pull>,
}

/// A mass that is spread evenly over faces.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedMass {
    pub faces: Vec<FaceId>,
    /// t.
    pub mass: f64,
}

/// Faces that cannot move along some axes of the part.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedHold {
    pub faces: Vec<FaceId>,
    pub axes: [bool; 3],
}

/// Each of `loads` as forces at places. All must stand on faces.
pub fn placed_loads(
    structure: &Structure,
    meshed: &Meshed,
    loads: &[Load],
) -> Result<Vec<PlacedLoad>, AnalysisError> {
    check(structure)?;
    refuse_any(structure, "a computation on a grid")?;
    if !is_one(structure) {
        return Err(refuse("only a single body can be put on a grid".into()));
    }
    check_loads(structure, loads)?;
    let of = |l: &Load| on_faces(structure, &meshed.mesh, l);
    loads.iter().map(of).collect()
}

fn on_faces(structure: &Structure, mesh: &Mesh, l: &Load) -> Result<PlacedLoad, AnalysisError> {
    let Load::Faces { faces, .. } = l else {
        return Err(refuse("only loads on faces can be put on a grid".into()));
    };
    let own = body_loads(
        structure,
        std::slice::from_ref(mesh),
        std::slice::from_ref(l),
    )?;
    let faces = faces.iter().map(|f| f.face).collect();
    Ok(PlacedLoad::of(faces, mesh, &own[0].forces))
}

impl PlacedLoad {
    fn of(faces: Vec<FaceId>, mesh: &Mesh, forces: &[f64]) -> PlacedLoad {
        let forces = mesh.nodes.iter().zip(forces.chunks_exact(3));
        PlacedLoad {
            faces,
            forces: forces
                .map(|(p, f)| (DVec3::from(*p), DVec3::from_slice(f)))
                .filter(|(_, f)| *f != DVec3::ZERO)
                .collect(),
        }
    }
}

/// Is it one body that is held, whatever it carries?
fn is_alone(structure: &Structure) -> Result<(), AnalysisError> {
    if structure.bodies.len() == 1
        && structure.joints.is_empty()
        && structure.floating == Floating::Refused
    {
        Ok(())
    } else {
        Err(refuse("only a single body can be put on a grid".into()))
    }
}

/// Each of `loads` as [`placed_loads`] gives it, and those of the mass of the
/// body too: its weight, turning and being accelerated. What the body carries
/// pulls on the faces it stands on.
pub fn placed_actions(
    structure: &Structure,
    meshed: &Meshed,
    loads: &[Load],
) -> Result<Vec<PlacedAction>, AnalysisError> {
    check(structure)?;
    is_alone(structure)?;
    check_loads(structure, loads)?;
    let mesh: &Mesh = &meshed.mesh;
    let of = |l: &Load| {
        let Some(pull) = Pull::of(l, 0) else {
            return Ok(PlacedAction {
                on: vec![on_faces(structure, mesh, l)?],
                pull: None,
            });
        };
        let of = |m: &super::CarriedMass| {
            let mut forces = vec![0.0; 3 * mesh.nodes.len()];
            m.add_pull(&pull, mesh, &mut forces)?;
            let faces = m.faces.iter().map(|f| f.face).collect();
            Ok(PlacedLoad::of(faces, mesh, &forces))
        };
        let on: Result<Vec<PlacedLoad>, AnalysisError> = structure.masses.iter().map(of).collect();
        Ok(PlacedAction {
            on: on?,
            pull: Some(pull),
        })
    };
    loads.iter().map(of).collect()
}

/// The masses the body carries, for a vibration on a grid, where they are
/// spread over their faces.
pub fn placed_masses(structure: &Structure) -> Result<Vec<PlacedMass>, AnalysisError> {
    check(structure)?;
    is_alone(structure)?;
    let of = |m: &super::CarriedMass| {
        if let MassPlace::Point { at, inertia } = m.place {
            if at.is_some() || inertia != DVec3::ZERO {
                return Err(refuse(format!(
                    "{}: natural frequencies on a grid take a mass as spread over its faces; its \
                     own place and its moments of inertia would be left out. Spread it, or draw \
                     the body it stands for",
                    m.name
                )));
            }
        }
        Ok(PlacedMass {
            faces: m.faces.iter().map(|f| f.face).collect(),
            mass: 1e-3 * m.mass,
        })
    };
    structure.masses.iter().map(of).collect()
}

/// The restraints of a structure of one body, when they hold along the axes
/// of the part.
pub fn placed_holds(structure: &Structure) -> Result<Vec<PlacedHold>, AnalysisError> {
    check(structure)?;
    let solid = structure.bodies[0].solid;
    let mut out = Vec::new();
    for r in &structure.restraints {
        if !r.narrow.is_empty() {
            return Err(refuse(
                "an edge or a corner cannot be held on a grid: hold a face".into(),
            ));
        }
        for f in &r.faces {
            let axes = held_axes(r.hold, solid, f.face)?;
            if axes.contains(&true) {
                out.push(PlacedHold {
                    faces: vec![f.face],
                    axes,
                });
            }
        }
    }
    Ok(out)
}

fn held_axes(hold: Hold, solid: &Solid, face: FaceId) -> Result<[bool; 3], AnalysisError> {
    let along = match hold {
        Hold::Clamp => return Ok([true; 3]),
        Hold::Elastic { .. } | Hold::Resting { .. } => {
            return Err(refuse(
                "an elastic support cannot be put on a grid: use a clamp".into(),
            ))
        }
        Hold::Carried => {
            return Err(refuse(
                "motions out of another study cannot be put on a grid: use a clamp".into(),
            ))
        }
        Hold::Slide => match solid.faces.get(face).map(|f| &f.surface) {
            Some(Surface::Plane(p)) => p.x.cross(p.y).try_normalize().map(|n| vec![n]),
            _ => None,
        },
        Hold::Directions { values, .. } if values.iter().flatten().any(|v| *v != 0.0) => {
            return Err(refuse(
                "a displacement asked for cannot be put on a grid: hold the face at 0".into(),
            ))
        }
        Hold::Directions { axes, .. } => directions(&axes, hold.held()),
    };
    let blocked = along.and_then(|d| on_axes(&d));
    blocked.ok_or_else(|| {
        refuse(
            "a grid can hold a face only along X, Y or Z of the part: use a clamp, or turn the \
             part so that the face lies along them"
                .into(),
        )
    })
}

/// The directions `held` of `axes`; `None` when they change from point to
/// point.
fn directions(axes: &Axes, held: [bool; 3]) -> Option<Vec<DVec3>> {
    match *axes {
        // Radial and tangential together are all that is square to the axis.
        Axes::Around { direction, .. } if held[0] == held[1] => {
            let axis = direction.try_normalize()?;
            let u = axis.any_orthonormal_vector();
            let across = held[0].then_some([u, axis.cross(u)]);
            let along = held[2].then_some(axis);
            Some(across.into_iter().flatten().chain(along).collect())
        }
        Axes::Around { .. } => None,
        _ => Some(axes.held_at(DVec3::ZERO, held)),
    }
}

/// The axes of the part in the span of `directions`, unit vectors square to
/// each other; `None` when these axes are not all of the span.
fn on_axes(directions: &[DVec3]) -> Option<[bool; 3]> {
    let within = |axis: DVec3| {
        let part: f64 = directions.iter().map(|d| d.dot(axis).powi(2)).sum();
        part > 1.0 - 1e-6
    };
    let axes = DVec3::AXES.map(within);
    let count = axes.iter().filter(|a| **a).count();
    (count == directions.len()).then_some(axes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structure::{Body, BodyFace, CarriedMass, Restraint};
    use crate::{Material, MeshSpec};
    use kangal_geom::primitive::make_box;

    /// A block of 20 by 10 by 10 that falls with 2 kg on one end: its own weight is
    /// told as a pull, that of the mass as a force of 2 g on the end.
    #[test]
    fn a_weight_is_a_pull_and_what_the_faces_carry() {
        let solid = make_box(&kangal_geom::geom::Frame::WORLD, 20.0, 10.0, 10.0).unwrap();
        let mesh = MeshSpec::of_size(5.0);
        let mut watch = crate::Watch {
            stage: &mut |_| true,
            stopped: || false,
        };
        let meshed = crate::mesh(&solid, &mesh, &mut watch).unwrap();
        let mass = |place| CarriedMass {
            name: "Motor".into(),
            faces: vec![BodyFace { body: 0, face: 0 }],
            mass: 2.0,
            place,
        };
        let mut structure = Structure {
            bodies: vec![Body {
                name: "Block".into(),
                solid: &solid,
                material: Material {
                    young: 70_000.0,
                    poisson: 0.33,
                },
                by_place: None,
                density: Some(2700.0),
                expansion: None,
                mesh,
            }],
            restraints: vec![Restraint {
                hold: Hold::Clamp,
                faces: vec![BodyFace { body: 0, face: 1 }],
                narrow: Vec::new(),
            }],
            masses: vec![mass(MassPlace::Spread)],
            ..Structure::default()
        };
        let pull = DVec3::Z * -9810.0;
        let placed = placed_actions(&structure, &meshed, &[Load::Gravity { pull }]).unwrap();
        assert_eq!(placed[0].pull.map(|p| p.even), Some(pull));
        let sum: DVec3 = placed[0].on[0].forces.iter().map(|f| f.1).sum();
        assert!((sum.z + 19.62).abs() < 1e-9, "{sum}");
        assert_eq!(placed_masses(&structure).unwrap()[0].mass, 0.002);
        structure.masses[0] = mass(MassPlace::Point {
            at: Some(DVec3::X * 50.0),
            inertia: DVec3::ZERO,
        });
        assert!(placed_masses(&structure).is_err());
    }

    #[test]
    fn only_directions_along_the_axes_are_held() {
        let around = Axes::Around {
            point: DVec3::new(3.0, 4.0, 0.0),
            direction: DVec3::Z,
        };
        let of = |axes: Axes, held| directions(&axes, held).and_then(|d| on_axes(&d));
        assert_eq!(
            of(around, [true, true, false]),
            Some([true, true, false]),
            "a bearing"
        );
        assert_eq!(of(around, [false, false, true]), Some([false, false, true]));
        assert_eq!(of(around, [true, false, false]), None);
        assert_eq!(
            of(Axes::Part, [true, false, true]),
            Some([true, false, true])
        );
        let half = DVec3::new(1.0, 1.0, 0.0).normalize();
        let turned = Axes::Turned([half, DVec3::Z.cross(half), DVec3::Z]);
        assert_eq!(of(turned, [true, false, false]), None);
        assert_eq!(of(turned, [true, true, false]), Some([true, true, false]));
    }
}
