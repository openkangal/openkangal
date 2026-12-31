// SPDX-License-Identifier: AGPL-3.0-or-later
//! Things a structure carries that are not modelled: a mass at a point with
//! its moments of inertia, led by faces, or a mass spread over them
//! (docs/design/carried-masses.md).
//!
//! What accelerates the bodies pulls on them too: that is a force and a
//! moment on their faces, so statics need nothing else. In a vibration they
//! stand in the element layer as a point that follows the faces, or as shares
//! of the nodes. The faces stay free to deform.

use super::check::refuse;
use super::joints::middle;
use super::loads::BodyLoad;
use super::{BodyFace, Load, Structure};
use crate::compute::condition_error;
use crate::compute::solve_error;
use crate::supports::sides;
use crate::AnalysisError;
use glam::DVec3;
use kangal_fe::conditions::{force_and_moment, traction, NEWTON};
use kangal_fe::coupling::{FaceRef, Link, LinkKind, Model, Point};
use kangal_field::Mesh;

/// kg to t, the unit of mass that goes with N and mm.
const TONNE: f64 = 1e-3;

/// A mass the structure carries.
#[derive(Clone, Debug, PartialEq)]
pub struct CarriedMass {
    pub name: String,
    /// Of one body.
    pub faces: Vec<BodyFace>,
    /// kg.
    pub mass: f64,
    pub place: MassPlace,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MassPlace {
    /// All of it at a point the faces lead; `at` `None`: at their middle.
    /// `inertia`: the moments of inertia about X, Y and Z through the point,
    /// kg·mm².
    Point { at: Option<DVec3>, inertia: DVec3 },
    /// Even over the area of the faces.
    Spread,
}

/// How a load accelerates what has a mass, seen from it: the force on 1 kg.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull {
    /// Everywhere, mm/s².
    pub even: DVec3,
    /// About a line through `about`: the speed and its gain as vectors, rad/s
    /// and rad/s².
    pub about: DVec3,
    pub speed: DVec3,
    pub gain: DVec3,
}

impl Pull {
    pub(super) fn of(load: &Load, body: usize) -> Option<Pull> {
        let still = Pull {
            even: DVec3::ZERO,
            about: DVec3::ZERO,
            speed: DVec3::ZERO,
            gain: DVec3::ZERO,
        };
        let turning = |point: DVec3, direction: DVec3, speed: f64, gain: f64| {
            let axis = direction.normalize_or_zero();
            Pull {
                about: point,
                speed: speed * axis,
                gain: gain * axis,
                ..still
            }
        };
        match *load {
            Load::Gravity { pull } => Some(Pull {
                even: pull,
                ..still
            }),
            Load::Spin {
                point,
                direction,
                speed,
                spin_up,
            } => Some(turning(point, direction, speed, spin_up)),
            Load::Turning {
                ref bodies,
                point,
                direction,
                speed,
            } if bodies.contains(&body) => Some(turning(point, direction, speed, 0.0)),
            _ => None,
        }
    }

    /// On 1 kg at `p`, mm/s².
    fn at(&self, p: DVec3) -> DVec3 {
        let arm = p - self.about;
        self.even - self.speed.cross(self.speed.cross(arm)) - self.gain.cross(arm)
    }

    /// The moment on something with these moments of inertia, N·mm.
    fn moment(&self, inertia: DVec3) -> DVec3 {
        let turning = self.speed.cross(inertia * self.speed) + inertia * self.gain;
        -NEWTON * turning
    }
}

impl CarriedMass {
    fn body(&self) -> usize {
        self.faces[0].body
    }

    fn faces(&self) -> Vec<usize> {
        self.faces.iter().map(|f| f.face).collect()
    }

    /// The element faces it stands on in the mesh of its body.
    fn sides(&self, mesh: &Mesh) -> Result<Vec<(u32, u8)>, AnalysisError> {
        let mut out = Vec::new();
        for f in &self.faces {
            out.extend_from_slice(sides(mesh, f.face).map_err(solve_error)?);
        }
        Ok(out)
    }

    /// The share of each node when it is spread; together 1.
    fn shares(&self, mesh: &Mesh) -> Result<Vec<(u32, f64)>, AnalysisError> {
        let sides = self.sides(mesh)?;
        let even = traction(mesh, &sides, |_| [1.0, 0.0, 0.0]).map_err(condition_error)?;
        // On curved parabolic faces a corner can come out a little below zero.
        let own = (0u32..).zip(even.values().chunks_exact(3));
        let own: Vec<(u32, f64)> = own.map(|(n, f)| (n, f[0])).filter(|s| s.1 > 0.0).collect();
        let area: f64 = own.iter().map(|s| s.1).sum();
        if !(area > 0.0) {
            return Err(refuse(format!("{}: its faces have no area", self.name)));
        }
        Ok(own.into_iter().map(|(n, s)| (n, s / area)).collect())
    }

    pub(super) fn add_pull(
        &self,
        pull: &Pull,
        mesh: &Mesh,
        to: &mut [f64],
    ) -> Result<(), AnalysisError> {
        match self.place {
            MassPlace::Spread => {
                for (n, share) in self.shares(mesh)? {
                    let at = 3 * n as usize;
                    let a = pull.at(DVec3::from(mesh.nodes[n as usize]));
                    let force = NEWTON * self.mass * share * a;
                    (0..3).for_each(|k| to[at + k] += force[k]);
                }
            }
            MassPlace::Point { at, inertia } => {
                let at = match at {
                    Some(at) => at,
                    None => middle(mesh, &self.faces())?,
                };
                let force = NEWTON * self.mass * pull.at(at);
                let moment = pull.moment(inertia);
                let own = self.sides(mesh)?;
                let own = force_and_moment(mesh, &own, force.into(), moment.into(), at.into());
                let own = own.map_err(condition_error)?;
                to.iter_mut().zip(own.values()).for_each(|(a, b)| *a += b);
            }
        }
        Ok(())
    }
}

/// Can every mass be carried by what it stands on?
pub(super) fn check(structure: &Structure) -> Result<(), AnalysisError> {
    for m in &structure.masses {
        super::check::known(structure, &m.name, &m.faces)?;
        if m.faces.iter().any(|f| f.body != m.body()) {
            return Err(refuse(format!(
                "{}: its faces must belong to one body; give each body a mass of its own",
                m.name
            )));
        }
        let sound = |v: f64| v >= 0.0 && v.is_finite();
        let placed = match m.place {
            MassPlace::Spread => true,
            MassPlace::Point { at, inertia } => {
                at.is_none_or(|p| p.is_finite()) && inertia.to_array().into_iter().all(sound)
            }
        };
        if !(sound(m.mass) && placed) {
            return Err(refuse(format!(
                "{}: a mass and its moments of inertia must be zero or more",
                m.name
            )));
        }
    }
    Ok(())
}

/// Refuses masses in a study that would leave them out.
pub(super) fn refuse_any(structure: &Structure, what: &str) -> Result<(), AnalysisError> {
    match structure.masses.first() {
        Some(m) => Err(refuse(format!(
            "{}: {what} does not know carried masses yet; model it as a body",
            m.name
        ))),
        None => Ok(()),
    }
}

/// Adds what `load` does to the bodies through the masses they carry.
pub(super) fn add_pulls(
    structure: &Structure,
    meshes: &[Mesh],
    load: &Load,
    out: &mut [BodyLoad],
) -> Result<(), AnalysisError> {
    for m in &structure.masses {
        let b = m.body();
        if let Some(pull) = Pull::of(load, b) {
            m.add_pull(&pull, &meshes[b], &mut out[b].forces)?;
        }
    }
    Ok(())
}

/// Puts the masses into the element layer for a study that swings.
pub(super) fn add_to(structure: &Structure, model: &mut Model) -> Result<(), AnalysisError> {
    for (i, m) in structure.masses.iter().enumerate() {
        let b = m.body();
        let mass = TONNE * m.mass;
        match m.place {
            MassPlace::Spread => {
                let shares = m.shares(&model.bodies[b].mesh)?.into_iter();
                let lumps = shares.map(|(n, share)| (n, share * mass));
                model.bodies[b].lumps.extend(lumps);
            }
            MassPlace::Point { at, inertia } => {
                let mesh = &mut model.bodies[b].mesh;
                let place = match at {
                    Some(at) => at,
                    None => middle(mesh, &m.faces())?,
                };
                let own = m.sides(mesh)?;
                let set = format!("mass:{i}");
                mesh.side_sets.insert(set.clone(), own);
                let mut point = Point::new(m.name.clone(), place.into());
                point.mass = mass;
                point.inertia = (TONNE * inertia).into();
                let point = model.point(point);
                model.links.push(Link {
                    name: m.name.clone(),
                    point,
                    face: FaceRef::new(b, set),
                    kind: LinkKind::Spreading,
                    zone: None,
                });
            }
        }
    }
    Ok(())
}
