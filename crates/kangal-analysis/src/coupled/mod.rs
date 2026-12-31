// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several fields in one element on solids (docs/design/coupled-fields.md): the
//! crate that solves, `kangal-coupled`, knows no solids; here bodies that touch get
//! one mesh with shared nodes, and the answer is brought back to their skins.

mod moisture;
mod piezo;
mod settling;

pub use kangal_coupled::moisture::Soaks;
pub use kangal_coupled::piezo::{AtFrequency, Ceramic, Drive, Swing};
pub use kangal_coupled::settling::Ground as WetGround;
pub use moisture::{compute_moisture, MoistureCase, MoistureMoment, MoistureResult};
pub use piezo::{
    compute_piezo, compute_piezo_motions, compute_piezo_swing, PiezoCase, PiezoCeramic,
    PiezoElectrode, PiezoMade, PiezoMotion, PiezoMotions, PiezoResult, PiezoSwing,
};
pub use settling::{compute_settling, SettlingCase, SettlingMoment, SettlingResult};

use crate::electro::{space, Skins, Space, SpaceRoom};
use crate::structure::{BodyFace, BodyRange};
use crate::{Action, AnalysisError, Axes, Hold, Load, MeshSpec, Restraint, Stage, Watch};
use glam::DVec3;
use kangal_coupled::{CoupledError, Mesh, Side, Six, Stand};
use kangal_geom::brep::Solid;
use kangal_volmesh::space::SkinTriangle;

/// A body with what holds and pushes it.
#[derive(Clone, Debug)]
pub struct CoupledBody<'a> {
    pub name: String,
    pub solid: &'a Solid,
    pub mesh: MeshSpec,
    pub restraints: Vec<Restraint>,
    pub loads: Vec<Load>,
}

/// The skins the pictures stand on, each body with nodes of its own.
#[derive(Clone, Debug, Default)]
pub struct CoupledSkin {
    pub nodes: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    /// The face of its body each triangle lies on.
    pub faces: Vec<u32>,
    pub bodies: Vec<BodyRange>,
    /// Of each node that in the mesh and its body.
    of: Vec<(usize, usize)>,
}

pub(crate) fn coupled_error(e: CoupledError) -> AnalysisError {
    match e {
        CoupledError::Stopped => AnalysisError::Stopped,
        CoupledError::Solve(why) => AnalysisError::Solve(why),
        CoupledError::Bad(why) => AnalysisError::Condition(why),
    }
}

/// The room around the bodies is meshed along and thrown away: as small as it may be.
const ROOM: f64 = 1.2;

/// One mesh of all bodies, without a room.
pub(crate) struct Joined {
    pub mesh: Mesh,
    pub skins: Vec<Vec<SkinTriangle>>,
    pub notes: Vec<String>,
}

impl Joined {
    fn of(bodies: &[CoupledBody], watch: &mut Watch) -> Result<Joined, AnalysisError> {
        if !(watch.stage)(Stage::Mesh) {
            return Err(AnalysisError::Stopped);
        }
        let own: Vec<_> = (bodies.iter())
            .map(|b| (b.name.as_str(), b.solid, &b.mesh))
            .collect();
        let room = SpaceRoom {
            times: ROOM,
            ..SpaceRoom::default()
        };
        let made = space(&own, &room, Vec::new(), watch)?;
        let (out, _) = Joined::from_space(&made, &vec![true; bodies.len()])?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        Ok(out)
    }

    /// The bodies of `space` that are to be kept, and the number each of the elements
    /// has there. All bodies keep their numbers.
    pub fn from_space(space: &Space, keep: &[bool]) -> Result<(Joined, Vec<usize>), AnalysisError> {
        let kept = |t: &usize| {
            let region = space.mesh.region[*t] as usize;
            region > 0 && keep[region - 1]
        };
        let elements: Vec<usize> = (0..space.mesh.tets.len()).filter(kept).collect();
        let mut number = vec![u32::MAX; space.mesh.nodes.len()];
        let mut nodes = Vec::new();
        let mut tets = Vec::with_capacity(elements.len());
        for t in &elements {
            tets.push(space.mesh.tets[*t].map(|n| {
                let own = &mut number[n as usize];
                if *own == u32::MAX {
                    *own = nodes.len() as u32;
                    nodes.push(space.mesh.nodes[n as usize]);
                }
                *own
            }));
        }
        let body: Vec<u32> = (elements.iter())
            .map(|t| space.mesh.region[*t] - 1)
            .collect();
        let skins = space.skins.iter().zip(keep).map(|(skin, keep)| {
            let own = skin.iter().filter(|_| *keep).map(|t| SkinTriangle {
                nodes: t.nodes.map(|n| number[n as usize]),
                face: t.face,
            });
            own.collect()
        });
        let out = Joined {
            mesh: Mesh::new(&nodes, &tets, &body).map_err(coupled_error)?,
            skins: skins.collect(),
            notes: space.notes.clone(),
        };
        Ok((out, elements))
    }

    pub fn sides(&self, on: &[BodyFace]) -> Result<Vec<Side>, AnalysisError> {
        let own = on.iter().flat_map(|f| {
            let all = self.skins[f.body].iter();
            all.filter(|t| t.face == f.face)
        });
        let side = |t: &SkinTriangle| self.mesh.side(t.nodes);
        let sides: Option<Vec<Side>> = own.map(side).collect();
        sides.ok_or_else(|| AnalysisError::Solve("a face lost its elements".into()))
    }

    fn on_body(&self, body: usize, faces: &[usize]) -> Result<Vec<Side>, AnalysisError> {
        let on: Vec<BodyFace> = faces.iter().map(|f| BodyFace { body, face: *f }).collect();
        self.sides(&on)
    }

    pub fn stands(&self, bodies: &[CoupledBody]) -> Result<Vec<Stand>, AnalysisError> {
        let mut out = Vec::new();
        for (n, b) in bodies.iter().enumerate() {
            for r in b.restraints.iter().filter(|r| !r.faces.is_empty()) {
                out.push(Stand {
                    sides: self.on_body(n, &r.faces)?,
                    hold: hold(&r.hold)?,
                });
            }
        }
        Ok(out)
    }

    pub fn loads(
        &self,
        bodies: &[CoupledBody],
    ) -> Result<Vec<kangal_coupled::Load>, AnalysisError> {
        let mut out = Vec::new();
        for (n, b) in bodies.iter().enumerate() {
            for l in &b.loads {
                let sides = self.on_body(n, &l.faces)?;
                out.push(match l.action {
                    Action::Pressure(p) => kangal_coupled::Load::Pressure(sides, p),
                    Action::Force(f) => kangal_coupled::Load::Force(sides, f.to_array()),
                    Action::NormalForce(f) => {
                        let area: f64 = sides.iter().map(|s| self.area(s)).sum();
                        kangal_coupled::Load::Pressure(sides, f / area)
                    }
                    _ => {
                        return Err(AnalysisError::Condition(
                            "such a study takes a Force and a Pressure on faces, no other load \
                             of a structure"
                                .into(),
                        ))
                    }
                });
            }
        }
        Ok(out)
    }

    fn area(&self, s: &Side) -> f64 {
        let p = [0, 1, 2].map(|k| DVec3::from(self.mesh.nodes[s[k] as usize]));
        0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length()
    }

    /// The volume of each body, mm³.
    pub fn volumes(&self) -> Vec<f64> {
        let mut out = vec![0.0; self.skins.len()];
        for (t, b) in self.mesh.tets.iter().zip(&self.mesh.body) {
            out[*b as usize] += self.volume(t);
        }
        out
    }

    fn volume(&self, t: &[u32; 10]) -> f64 {
        let p = [0, 1, 2, 3].map(|k| DVec3::from(self.mesh.nodes[t[k] as usize]));
        (p[1] - p[0]).dot((p[2] - p[0]).cross(p[3] - p[0])) / 6.0
    }

    pub fn skin(&self) -> CoupledSkin {
        let laid = Skins::laid(&self.mesh.nodes, &self.skins);
        CoupledSkin {
            nodes: laid.nodes,
            triangles: laid.triangles,
            faces: laid.faces,
            bodies: laid.bodies,
            of: laid.of.iter().map(|(n, region)| (*n, region - 1)).collect(),
        }
    }

    /// Values at the corners of the elements as their mean by volume at the nodes of
    /// the skin, each body for itself.
    pub fn means<const N: usize>(
        &self,
        skin: &CoupledSkin,
        at: impl Fn(usize, usize) -> [f64; N],
    ) -> Vec<[f64; N]> {
        let mut own = std::collections::HashMap::new();
        for of in &skin.of {
            own.insert(*of, ([0.0; N], 0.0));
        }
        for (t, (conn, body)) in self.mesh.tets.iter().zip(&self.mesh.body).enumerate() {
            let volume = self.volume(conn);
            for k in 0..4 {
                if let Some((sum, whole)) = own.get_mut(&(conn[k] as usize, *body as usize)) {
                    for (s, v) in sum.iter_mut().zip(at(t, k)) {
                        *s += volume * v;
                    }
                    *whole += volume;
                }
            }
        }
        let mean = |of: &(usize, usize)| {
            let (sum, whole) = own[of];
            sum.map(|s| if whole > 0.0 { s / whole } else { 0.0 })
        };
        skin.of.iter().map(mean).collect()
    }
}

impl CoupledSkin {
    /// Values of the nodes of the mesh at those of the skin.
    pub(crate) fn pick<T: Copy>(&self, of: &[T]) -> Vec<T> {
        self.of.iter().map(|(n, _)| of[*n]).collect()
    }
}

/// The area of faces, mm².
pub fn area_of(solid: &Solid, faces: &[usize]) -> Result<f64, AnalysisError> {
    let own = faces.iter().map(|f| {
        let found = kangal_geom::measure::face_properties(solid, *f);
        found.map(|p| p.area)
    });
    let sum: Option<f64> = own.sum();
    sum.ok_or_else(|| AnalysisError::Solve("a face has no area".into()))
}

fn hold(of: &Hold) -> Result<kangal_coupled::Hold, AnalysisError> {
    Ok(match of {
        Hold::Clamp => kangal_coupled::Hold::Clamp,
        Hold::Slide => kangal_coupled::Hold::Slide,
        Hold::Directions { axes, values } => {
            let axes = match axes {
                Axes::Part => [DVec3::X, DVec3::Y, DVec3::Z],
                Axes::Turned(axes) => *axes,
                Axes::Around { .. } => {
                    return Err(AnalysisError::Condition(
                        "such a study holds directions along straight axes, not around one".into(),
                    ))
                }
            };
            let own = axes.iter().zip(values);
            let own = own.filter_map(|(a, v)| Some((a.to_array(), (*v)?)));
            kangal_coupled::Hold::Along(own.collect())
        }
        Hold::Elastic { .. } | Hold::Resting { .. } => {
            return Err(AnalysisError::Condition(
                "such a study takes a Clamp, a Slider and held directions, no bed of springs"
                    .into(),
            ))
        }
        Hold::Carried => {
            return Err(AnalysisError::Condition(
                "such a study does not take the displacements of another study".into(),
            ))
        }
    })
}

/// The stress as one number, of the six at the skin.
fn von_mises(stress: &[Six]) -> Vec<f64> {
    stress.iter().map(kangal_coupled::von_mises).collect()
}

fn vectors(of: &[[f64; 3]]) -> Vec<DVec3> {
    of.iter().map(|v| DVec3::from(*v)).collect()
}

#[cfg(test)]
mod tests;
