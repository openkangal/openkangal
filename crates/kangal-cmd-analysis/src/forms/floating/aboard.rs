// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies of a study as a craft: which are its hull, what is aboard, and where water must
//! not come.

use super::refuse;
use crate::analysis::{Settings, FLOAT_BODY, FLOAT_OPENING, FLOAT_WEIGHT};
use crate::engines::{BodyOf, Job};
use crate::forms::particles::places::faces_of;
use crate::forms::particles::scene::loads_of;
use crate::measure::solid_mass_properties;
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_float::{Craft, Loaded, Skin, Tank};
use kangal_kernel::brep::Solid;
use kangal_kernel::tess::face_triangles;
use kangal_kernel::uv::edge_samples;

/// kg/m³ in kg/mm³.
const DENSITY: f64 = 1e-9;
/// Chords of a full circle.
const SEGMENTS: usize = 180;
/// Corners this near are one, mm.
const SAME: f64 = 1e-5;

/// Something with its mass.
pub(super) struct Heavy {
    pub name: String,
    /// kg
    pub mass: f64,
    pub middle: DVec3,
    /// With its hollows; none for a mass at a place.
    skin: Option<Skin>,
}

/// A place water must not reach.
pub(super) struct Dry {
    pub name: String,
    points: Vec<DVec3>,
}

impl Dry {
    /// How deep its deepest point lies.
    pub fn depth(&self, of: impl Fn(DVec3) -> f64) -> f64 {
        let depths = self.points.iter().map(|p| of(*p));
        depths.fold(f64::NEG_INFINITY, kangal_field::larger)
    }
}

pub(super) struct Aboard {
    pub craft: Craft,
    pub up: DVec3,
    pub along: DVec3,
    /// In the order of the tanks of the craft.
    pub tanks: Vec<String>,
    pub weights: Vec<Heavy>,
    pub dry: Vec<Dry>,
    /// Is the mass of the craft typed, so that nobody knows where it lies?
    pub typed: bool,
    /// Do bodies stand for room that is not shut by the parts?
    pub has_room: bool,
}

/// A body as triangles, with all of its hollows, and its exact volume, mm³.
fn skin_of(b: &BodyOf) -> Result<(Skin, f64), AnalysisError> {
    let solid: &Solid = &b.solid.solid;
    let samples = edge_samples(solid, SEGMENTS);
    let mut triangles = Vec::new();
    for made in face_triangles(solid, &samples, SEGMENTS) {
        match made {
            Ok(made) => triangles.extend(made.iter().copied()),
            Err(_) => return refuse(format!("{}: a face could not be divided", b.name)),
        }
    }
    let skin = Skin { triangles };
    let volume = skin.volume();
    let exact = solid_mass_properties(solid).map_or(volume, |p| p.volume);
    Ok((skin, exact))
}

fn middle_of(skin: &Skin) -> DVec3 {
    let [low, high] = skin.reach(DVec3::Z);
    skin.below(DVec3::Z, high + (high - low)).middle
}

/// Its longest or its shortest way square to `up`.
fn along(hull: &Skin, up: DVec3, is_longer: bool) -> DVec3 {
    let mut ways = [DVec3::X, DVec3::Y, DVec3::Z].to_vec();
    ways.retain(|w| w.dot(up) < 0.5);
    let span = |w: DVec3| {
        let [low, high] = hull.reach(w);
        high - low
    };
    let first_is_longer = span(ways[0]) >= span(ways[1]);
    match first_is_longer == is_longer {
        true => ways[0],
        false => ways[1],
    }
}

/// What the bodies are, by their number; `None`: a part of the hull.
fn marks(job: &Job, bodies: &[BodyOf]) -> Result<Vec<Option<Settings>>, AnalysisError> {
    let mut out: Vec<Option<Settings>> = vec![None; bodies.len()];
    for (load, own) in loads_of(job, FLOAT_BODY.id) {
        for (body, _) in faces_of(job, bodies, load)? {
            out[body] = Some(own);
        }
    }
    Ok(out)
}

impl Aboard {
    pub fn of(job: &Job, bodies: &[BodyOf], s: &Settings) -> Result<Aboard, AnalysisError> {
        let marks = marks(job, bodies)?;
        let typed = s.chosen("weighs") == "typed";
        let mut hull = Skin::default();
        // Of the hull as it is and as triangles, to take back what the chords cut off.
        let mut volumes = [0.0; 2];
        let (mut weights, mut tanks, mut names) = (Vec::new(), Vec::new(), Vec::new());
        let mut has_room = false;
        for (b, mark) in bodies.iter().zip(&marks) {
            let (skin, exact) = skin_of(b)?;
            let is = mark.as_ref().map_or("hull", |m| m.chosen("is"));
            if let ("tank", Some(m)) = (is, mark) {
                let part = m.get("filled") / 100.0;
                let made = skin.volume();
                names.push(b.name.to_owned());
                tanks.push(Tank {
                    volume: made * part,
                    // As heavy as in the exact room.
                    density: m.get("density") * DENSITY * exact / made,
                    skin,
                });
                continue;
            }
            if is != "cargo" {
                let outside = skin.outside(SAME);
                let same = outside.triangles.len() == skin.triangles.len();
                let made = outside.volume();
                volumes[0] += if same { exact } else { made };
                volumes[1] += made;
                hull.triangles.extend(outside.triangles);
            }
            if is == "room" {
                has_room = true;
                continue;
            }
            if typed {
                continue;
            }
            let density = b.material.as_ref().map_or(0.0, |m| m.density);
            if density <= 0.0 {
                return refuse(format!(
                    "{}: it has no density. Give it a material, or type the mass of the craft",
                    b.name
                ));
            }
            weights.push(Heavy {
                name: b.name.to_owned(),
                mass: exact * density * DENSITY,
                middle: middle_of(&skin),
                skin: Some(skin),
            });
        }
        if hull.triangles.is_empty() {
            return refuse("every body is aboard: none is left to be the hull");
        }
        let three = |s: &Settings| DVec3::from(["x", "y", "z"].map(|id| s.get(id)));
        let at_place = |name: String, s: &Settings| Heavy {
            name,
            mass: s.get("mass"),
            middle: three(s),
            skin: None,
        };
        if typed {
            weights.push(at_place("The craft".into(), s));
        }
        for (load, own) in loads_of(job, FLOAT_WEIGHT.id) {
            weights.push(at_place(load.name.clone(), &own));
        }
        let mut dry = Vec::new();
        for (load, _) in loads_of(job, FLOAT_OPENING.id) {
            let mut points = Vec::new();
            for (body, face) in faces_of(job, bodies, load)? {
                let own = bodies[body].solid.mesh.tris.iter();
                let own = own.filter(|t| t.face as usize == face);
                points.extend(own.flat_map(|t| t.p));
            }
            dry.push(Dry {
                name: load.name.clone(),
                points,
            });
        }
        let up = match s.chosen("up") {
            "x" => DVec3::X,
            "y" => DVec3::Y,
            _ => DVec3::Z,
        };
        let mass: f64 = weights.iter().map(|w| w.mass).sum();
        let first: DVec3 = weights.iter().map(|w| w.middle * w.mass).sum();
        Ok(Aboard {
            along: along(&hull, up, s.chosen("along") != "shorter"),
            craft: Craft {
                density: s.get("water") * DENSITY * volumes[0] / volumes[1],
                hull,
                mass,
                middle: if mass > 0.0 {
                    first / mass
                } else {
                    DVec3::ZERO
                },
                tanks,
            },
            up,
            tanks: names,
            weights,
            dry,
            typed,
            has_room,
        })
    }

    /// Its weight by where it is.
    pub fn loaded(&self) -> Loaded<'_> {
        let mut out = Loaded::default();
        for w in &self.weights {
            match &w.skin {
                Some(skin) => out.bodies.push((skin, w.mass / skin.volume())),
                None => out.points.push((w.mass, w.middle)),
            }
        }
        out
    }
}
