// SPDX-License-Identifier: AGPL-3.0-or-later
//! Antenna on a Body study (docs/design/waves-on-bodies.md): the skin of the
//! bodies as triangles, the currents on it, and what is sent.

mod outcome;
mod window;

pub(in crate::forms) use window::WINDOW;

use super::super::sound::united;
use super::{asked, GIGA};
use crate::analysis::{Load as Kept, Settings, ANTENNA_ON_BODY, SMALL_ANTENNA};
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use glam::DVec3;
use kangal_analysis::sound::skin_mesh;
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_kernel::brep::Solid;
use kangal_surface_waves::{
    currents, own_shapes, Case, Ground, Skin, SkinError, SmallAntenna, MOST_FOR_SHAPES, SHARP,
};
use kangal_waves::wave_number;
use outcome::{Drawn, Sending};

struct OnBodyEngine;

/// Triangles made at the most when nobody gives their size: 6000 edges.
const MOST: f64 = 4000.0;
/// Edges for each triangle of a closed skin.
const EDGES: f64 = 1.5;
/// The longest edge of a triangle over the size asked for.
const LONGEST: f64 = 1.6;
/// The size where waves are very long, as a part of half the diagonal.
const COARSEST: f64 = 0.35;

fn told(e: SkinError) -> AnalysisError {
    match e {
        SkinError::Stopped => AnalysisError::Stopped,
        SkinError::Solve(why) => AnalysisError::Solve(why),
        e => AnalysisError::Condition(e.to_string()),
    }
}

/// An antenna with its name in the tree.
struct Named {
    name: String,
    antenna: SmallAntenna,
}

fn antennas(job: &Job) -> Result<Vec<Named>, AnalysisError> {
    let mut out = Vec::new();
    for l in &job.study.loads {
        let Kept::Form(f) = &l.what else { continue };
        if f.of.id != SMALL_ANTENNA.id {
            continue;
        }
        let of = |ids: [&str; 3]| ids.map(|id| f.settings.get(id));
        let along = of(["along_x", "along_y", "along_z"]);
        let antenna = SmallAntenna::of(of(["x", "y", "z"]), along)
            .map_err(|e| AnalysisError::Condition(format!("{}: {e}", l.name)))?;
        out.push(Named {
            name: l.name.clone(),
            antenna,
        });
    }
    Ok(out)
}

fn ground(s: &Settings) -> Result<Option<Ground>, AnalysisError> {
    let axis = match s.chosen("ground") {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        _ => return Ok(None),
    };
    let (mut point, mut normal) = ([0.0; 3], [0.0; 3]);
    point[axis] = s.get("ground_at");
    normal[axis] = 1.0;
    Ground::of(point, normal).map(Some).map_err(told)
}

/// The size of the triangles, mm: what the wave needs, as far as the equations stay
/// small enough for `most` triangles.
fn size(solid: &Solid, given: f64, k: f64, most: f64) -> f64 {
    if given > 0.0 {
        return given;
    }
    let drawn = kangal_kernel::tess::tessellate(solid);
    let area: f64 = (drawn.tris.iter())
        .map(|t| 0.5 * (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length())
        .sum();
    let (low, high) = drawn.bounds().unwrap_or((DVec3::ZERO, DVec3::ZERO));
    let wave = std::f64::consts::TAU / (k * SHARP * LONGEST);
    // An even triangle of this size has 0.433 of its square.
    let least = (area / (0.433 * most)).sqrt();
    let coarsest = COARSEST * 0.5 * (high - low).length();
    wave.min(coarsest).max(least)
}

/// Currents run on metal alone.
fn all_metal(job: &Job, bodies: &[BodyOf]) -> Result<(), AnalysisError> {
    for b in bodies {
        let Some(material) = &b.material else {
            continue;
        };
        if !material.full_data().conducts_at(job.kelvin()) {
            return Err(AnalysisError::Condition(format!(
                "{} is no metal: this study knows currents on metal only. Take it out of the \
                 study; what it does to the waves is then missing",
                b.name
            )));
        }
    }
    Ok(())
}

impl OnBodies for OnBodyEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = asked(job, &ANTENNA_ON_BODY)?;
        all_metal(job, bodies)?;
        let sends = s.chosen("find") == "sent";
        let named = if sends { antennas(job)? } else { Vec::new() };
        if sends && named.is_empty() {
            let why = "no antenna sends: add a Small Antenna, or ask for the own currents";
            return Err(AnalysisError::Condition(why.into()));
        }
        let k = wave_number(GIGA * s.get("frequency"));
        let ground = ground(&s)?;
        let whole = united(bodies)?;
        if !(watch.stage)(Stage::Mesh) {
            return Err(AnalysisError::Stopped);
        }
        let most = if sends {
            MOST
        } else {
            0.8 * MOST_FOR_SHAPES as f64 / EDGES
        };
        let size = size(&whole.solid, s.get("elements"), k, most);
        let (surface, faces) = skin_mesh(&whole.solid, size, &|_| true, watch.stopped)?;
        let skin = Skin::of(&surface.points, &surface.triangles).map_err(told)?;
        let case = Case::of(&skin, k, ground).map_err(told)?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let drawn = Drawn {
            surface: &surface,
            faces,
            skin: &skin,
        };
        if !sends {
            let count = s.count("shapes") as usize;
            let shapes = own_shapes(&case, count, &watch.stopped).map_err(told)?;
            return Ok(outcome::of_shapes(drawn, &shapes, k));
        }
        let own: Vec<SmallAntenna> = named.iter().map(|n| n.antenna).collect();
        let found = currents(&case, &own, &watch.stopped).map_err(told)?;
        if (watch.stopped)() {
            return Err(AnalysisError::Stopped);
        }
        let sending = named.into_iter().zip(found);
        let sending = sending.map(|(n, around)| Sending::of(n.name, n.antenna, around));
        Ok(outcome::of_antennas(
            drawn,
            sending.collect(),
            s.get("power"),
            s.get("phase"),
        ))
    }
}
