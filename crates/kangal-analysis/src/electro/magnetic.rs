// SPDX-License-Identifier: AGPL-3.0-or-later
//! The magnetic field of steady currents, magnets and iron: what goes in,
//! and the way from there to the result.

use super::extra::{follow, MagneticExtra};
use super::magnetic_result::{magnetic_result, MagneticResult};
use super::magnets::materials;
use super::space::{on_spaces, Space, SpaceRoom};
use super::stretch::stretched;
use super::windings::Currents;
use crate::field_finer::{of_forces, of_matrix, OnMesh};
use crate::finer::Followed;
use crate::structure::BodyFace;
use crate::{AnalysisError, MeshSpec, Refine, Stage, Watch};
use glam::DVec3;
use kangal_electro::magnetic::{magnetic_mistakes, MagneticModel};
use kangal_electro::{Order, SolveOptions};
use kangal_geom::brep::Solid;

pub use kangal_electro::magnetic::Way;

/// Bodies, the currents in them, and the room around them.
#[derive(Clone, Debug)]
pub struct MagneticCase<'a> {
    pub bodies: Vec<MagneticBody<'a>>,
    pub sources: Vec<MagneticSource>,
    pub room: SpaceRoom,
    /// The permeability of what fills the room, over that of empty space.
    pub around: f64,
    /// The flux density changes linearly inside an element, not even.
    pub second_order: bool,
    pub extra: MagneticExtra<'a>,
}

#[derive(Clone, Debug)]
pub struct MagneticBody<'a> {
    pub name: String,
    pub solid: &'a Solid,
    pub mesh: MeshSpec,
    pub law: MagneticLaw,
    /// Ω·mm; `None`: not known, or it does not conduct.
    pub resistivity: Option<f64>,
    /// V·s/mm², of a material that can be a magnet.
    pub remanence: Option<f64>,
    /// A/mm.
    pub coercivity: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MagneticLaw {
    /// The permeability over that of empty space.
    Straight(f64),
    /// Points `[A/mm, V·s/mm²]` from (0, 0) on.
    Curve(Vec<[f64; 2]>),
}

/// A current or a magnetisation, on faces.
#[derive(Clone, Debug, PartialEq)]
pub struct MagneticSource {
    pub name: String,
    pub on: Vec<BodyFace>,
    pub gives: MagneticGives,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MagneticGives {
    /// The body of the faces is a coil. The current goes right-handed about
    /// an axis: out of a flat face through the middle of the body, or the one
    /// of a round face, upwards.
    Coil {
        /// In one turn, A.
        current: f64,
        turns: f64,
        way: Way,
        /// The part of the section that is metal.
        filled: f64,
    },
    /// A, into solid metal.
    In(f64),
    /// Where the currents of all `In` leave.
    Out,
    /// The bodies of the faces are magnets.
    Magnet {
        way: Magnetized,
        /// V·s/mm²; `None`: that of the material.
        remanence: Option<f64>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Magnetized {
    /// A unit vector.
    Along(DVec3),
    /// Out of the picked face, which is flat.
    OutOfFace,
    /// Away from the axis of the picked face, which is round.
    FromAxis,
    /// Towards it.
    ToAxis,
}

/// The place and direction of the axis a face has. `up`: a round face, whose
/// axis has no direction of its own, gets the one along +X, +Y or +Z that is
/// nearest.
pub(super) enum FaceAxis {
    /// Its outward normal.
    Flat(DVec3),
    Round {
        point: DVec3,
        up: DVec3,
    },
}

impl MagneticCase<'_> {
    pub(super) fn axis(&self, on: BodyFace) -> Option<FaceAxis> {
        use kangal_geom::surface::Surface;
        let face = &self.bodies[on.body].solid.faces[on.face];
        if let Some(p) = face.plane() {
            return Some(FaceAxis::Flat(p.x.cross(p.y).normalize()));
        }
        let frame = match &face.surface {
            Surface::Cylinder(c) => c.frame,
            Surface::Cone(c) => c.frame,
            Surface::Torus(t) => t.frame,
            _ => return None,
        };
        let z = frame.z.normalize();
        let most = z.abs().max_element();
        let own = z.to_array().into_iter().find(|v| v.abs() >= most - 1e-9);
        Some(FaceAxis::Round {
            point: frame.origin,
            up: if own.unwrap_or(1.0) < 0.0 { -z } else { z },
        })
    }

    pub(super) fn check(&self) -> Result<(), AnalysisError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        let refuse = |name: &str, what: &str| {
            let text = format!("{name}: the {what} is not above 0");
            Err(AnalysisError::Condition(text))
        };
        if !good(self.around) {
            return refuse("the room", "permeability");
        }
        if !good(self.extra.bend) {
            return refuse("the magnets", "width of the knee");
        }
        if let Some(before) = &self.extra.before {
            if before.bodies.len() != self.bodies.len() || !before.times.is_finite() {
                return Err(AnalysisError::BadInput("what was before"));
            }
        }
        let before = self.extra.before.iter();
        for b in (self.bodies.iter()).chain(before.flat_map(|b| &b.bodies)) {
            if matches!(b.law, MagneticLaw::Straight(p) if !good(p)) {
                return refuse(&b.name, "permeability");
            }
            let others = [
                (b.resistivity, "resistivity"),
                (b.remanence, "remanence"),
                (b.coercivity, "coercivity"),
            ];
            if let Some((_, what)) = others.iter().find(|(v, _)| !v.is_none_or(good)) {
                return refuse(&b.name, what);
            }
        }
        Ok(())
    }
}

/// The field of `case`.
pub fn compute_magnetic(
    case: &MagneticCase,
    watch: &mut Watch,
) -> Result<MagneticResult, AnalysisError> {
    magnetic(case, None, watch)
}

/// The same on finer meshes until the inductances, the forces and the energy
/// stand still.
pub fn compute_magnetic_finer(
    case: &MagneticCase,
    refine: Refine,
    watch: &mut Watch,
) -> Result<MagneticResult, AnalysisError> {
    magnetic(case, Some(refine), watch)
}

fn magnetic(
    case: &MagneticCase,
    refine: Option<Refine>,
    watch: &mut Watch,
) -> Result<MagneticResult, AnalysisError> {
    case.check()?;
    let bodies: Vec<_> = (case.bodies.iter())
        .map(|b| (b.name.as_str(), b.solid, &b.mesh))
        .collect();
    let mut run = |space: &Space, judging: bool, watch: &mut Watch| {
        let (result, mistakes) = on_space(case, space, judging, watch)?;
        Ok(OnMesh {
            followed: followed(&result, 2.0 * space.outside.radius),
            result,
            mistakes,
        })
    };
    let on = (bodies.as_slice(), &case.room);
    let found = on_spaces(on, case.second_order, refine, watch, &mut run)?;
    let mut out = found.result;
    out.finer = found.finer;
    Ok(out)
}

/// What has to stand still from mesh to mesh. `span`: of the room, mm.
fn followed(r: &MagneticResult, span: f64) -> Vec<Followed> {
    let row = |row: &Vec<f64>| row.iter().map(|l| [*l, 0.0]).collect();
    let rows: Vec<Vec<[f64; 2]>> = r.inductance.iter().map(row).collect();
    let largest = (r.windings.iter()).fold(0.0, |m, w| kangal_field::larger(m, w.linkage.abs()));
    let linkages = r.windings.iter().map(|w| Followed {
        value: w.linkage,
        aside: 0.0,
        against: largest,
    });
    let forces = r.of_bodies.iter().map(|b| b.force);
    let mut out = vec![Followed::itself(r.energy)];
    out.extend(of_matrix(&rows));
    out.extend(linkages);
    out.extend(of_forces(forces, r.energy, span));
    out
}

/// The field on one mesh; `judging`: also where it is wrong.
fn on_space(
    case: &MagneticCase,
    space: &Space,
    judging: bool,
    watch: &mut Watch,
) -> Result<(MagneticResult, Option<Vec<f64>>), AnalysisError> {
    let comes_in = |s: &MagneticSource| matches!(s.gives, MagneticGives::In(_));
    let said = match case.sources.iter().any(comes_in) {
        true => case.room.said_of_currents(),
        false => None,
    };
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let options = SolveOptions {
        order: match case.second_order {
            true => Order::Second,
            false => Order::First,
        },
        stopped: &watch.stopped,
        ..SolveOptions::default()
    };
    let currents = Currents::of(case, space, &options)?;
    let model = MagneticModel {
        mesh: &space.mesh,
        materials: materials(case, &case.bodies)?,
        windings: currents.windings.clone(),
        outside: space.outside,
    };
    let found = follow(case, space, &currents, &model, &options, &mut *watch.stage)?;
    let mistakes = match judging {
        true => magnetic_mistakes(&model, &found.state),
        false => None,
    };
    let stretched = stretched(case, space, &found.state, watch)?;
    let mut out = magnetic_result(case, space, &model, &currents, &found);
    out.stretched = stretched;
    out.notes.extend(said);
    out.notes.extend(found.notes);
    Ok((out, mistakes))
}
