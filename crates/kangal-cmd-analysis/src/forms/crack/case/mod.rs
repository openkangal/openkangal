// SPDX-License-Identifier: AGPL-3.0-or-later
//! Crack study (docs/design/cracks.md, "Crack"): the static case it goes
//! on from is solved again with a crack in the mesh of one of its bodies,
//! and again after each step of growth. What it asks for and gives is
//! `kangal_model::analysis::CRACK_CASE`.

mod metal;
mod outcome;
mod tough;
mod window;

pub(in crate::forms) use window::WINDOW;

use super::words::{opened, under_pressure};
use super::{limit, place, pressure, why};
use crate::analysis::{Settings, Study, Values, CRACK_CASE};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_fields::Fields;
use crate::analysis_structure::{case_of, solved_bodies, StructureCase};
use crate::build::Shape;
use crate::engines::loaded::{loads_under, single_under, UNLINKED};
use crate::engines::{on_faces, Computed, Job, OnMesh, Outcome, Parts};
use crate::joint_rating::joint_values;
use kangal_analysis::structure::crack::{compute_crack_on, CrackAt, CrackResult, FrontLine};
use kangal_analysis::{AnalysisError, Meshed, Watch};
use kangal_crack::front::FrontPoint;
use kangal_crack::growth::{follow, End, Growing, Grown, GrownHistory, Steps};
use kangal_crack::{Contour, CrackError, Flat, Turned};
use outcome::Found;

/// The progress of loads that rise, in stages.
const RISING: usize = 100;

struct CrackEngine;

/// What is computed.
struct Of<'a> {
    job: &'a Job<'a>,
    case: &'a StructureCase<'a>,
    on: &'a [&'a Meshed],
}

/// How the crack is put into its body, whatever its outline.
struct Opening {
    body: usize,
    size: f64,
    rings: usize,
    pressure: f64,
}

impl Opening {
    fn at(&self, contour: &Contour) -> CrackAt {
        CrackAt {
            body: self.body,
            contour: contour.clone(),
            size: self.size,
            rings: self.rings,
            pressure: self.pressure,
        }
    }
}

/// The part with the crack as it was found.
struct Picture {
    front: Vec<FrontLine>,
    area: f64,
    elements: usize,
    parts: Parts,
    fields: Fields,
}

/// How the metal at the front answers. Under loads that come and go it stays
/// elastic.
fn metal(s: &Settings) -> &'static str {
    match s.is_on("repeats") {
        true => "elastic",
        false => s.chosen("metal"),
    }
}

fn settings(study: &Study) -> Option<Settings> {
    let form = study.kind.form().filter(|f| f.of.id == CRACK_CASE.id);
    form.map(|f| f.settings)
}

/// The times it is solved at most.
fn steps(s: &Settings) -> usize {
    match (s.is_on("repeats"), metal(s)) {
        (true, _) => s.count("steps"),
        (_, "tears") => s.count("tear_steps") + 1,
        _ => 1,
    }
}

fn flat(s: &Settings) -> Flat {
    let (depth, half_length) = (s.get("depth"), s.get("length"));
    match s.chosen("shape") {
        "inside" => Flat::Inside {
            half_height: depth,
            half_length,
            below: s.get("below"),
        },
        "through" => Flat::Through { half_length },
        "side" => Flat::Side { depth },
        _ => Flat::Round { depth, half_length },
    }
}

impl OnMesh for CrackEngine {
    fn stages(&self, study: &Study) -> usize {
        let of = |s: Settings| match metal(&s) {
            "yields" => RISING,
            _ => 2 * steps(&s),
        };
        settings(study).map_or(2, of)
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let loaded = job.loaded().ok_or(UNLINKED)?;
        let (structure, loads) = single_under(job, loaded, solid, meshed)?;
        let of = StructureCase {
            structure,
            loads,
            bodies: Vec::new(),
            connections: Vec::new(),
            dampers: Vec::new(),
        };
        compute(job, &of, &[meshed], watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let loaded = job.loaded().ok_or(UNLINKED)?;
        let mut of = case_of(job.a, loaded, job.source, meshes.plan(job.a, job.study)?)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let on: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        of.loads = loads_under(job, &mut of.structure, &of.loads, &on, meshes, watch)?;
        compute(job, &of, &on, watch)
    }
}

/// The picture of a crack in an elastic part.
fn picture(of: &Of, body: usize, r: CrackResult) -> Picture {
    let mut meshed = of.on.to_vec();
    meshed[body] = &r.meshed;
    let result = r.result;
    Picture {
        front: r.front,
        area: r.area,
        elements: result.field.elements,
        parts: Parts {
            bodies: solved_bodies(&of.case.bodies, &result.bodies),
            joints: joint_values(of.job, of.case, &result),
            notes: result.notes,
        },
        fields: on_faces(Fields::of_static(result.field, true), &meshed),
    }
}

/// A crack that is not followed, with what its front carries.
fn as_found(contour: Contour, points: Vec<FrontPoint>, poisson: f64) -> GrownHistory {
    let ks = points.iter().map(|p| p.as_one(poisson));
    GrownHistory {
        end: End::Lasts,
        steps: vec![Grown {
            repeats: 0.0,
            moved: 0.0,
            largest: ks.fold(0.0, kangal_field::larger),
            contour,
            points,
        }],
    }
}

fn points_of(front: &[FrontLine]) -> Vec<FrontPoint> {
    let points = front.iter().flat_map(|l| l.points.iter().copied());
    points.collect()
}

/// The bodies as the static case holds and loads them, on their meshes `on`.
fn compute(job: &Job, case: &StructureCase, on: &[&Meshed], watch: &mut Watch) -> Outcome {
    let s = settings(job.study).ok_or(AnalysisError::BadInput("the settings of the crack"))?;
    if !job.parabolic() {
        return Err(why(
            "the front of a crack needs parabolic elements: choose them in the mesh of this study",
        ));
    }
    let of = Of { job, case, on };
    let bodies = job.bodies()?;
    let body = place::body_of(job, &bodies)?;
    let at = place::read(job, &bodies)?;
    let kelvin = job.kelvin();
    let limit = limit::limit(&bodies[body], kelvin)?;
    let flat = flat(&s);
    let turned = Turned {
        around: s.get("around"),
        leaning: s.get("leaning"),
    };
    let inside = matches!(flat, Flat::Inside { .. });
    let smallest = flat.smallest(&at);
    let contour = flat.at(&at, turned)?;
    let opening = Opening {
        body,
        size: smallest / s.count("elements") as f64,
        rings: s.count("rings"),
        pressure: pressure::entering(job, &bodies, &s, job.loaded(), inside)?,
    };
    let poisson = case.structure.bodies[body].material.poisson;
    // The step of a crack that turns, when it had to be longer than asked.
    let mut stretched = None;
    let (mut rising, mut slowly) = (None, None);

    let (picture, history) = if metal(&s) == "yields" {
        let (picture, own) = metal::yielding(&of, &s, &opening, &contour, watch)?;
        rising = Some(own);
        let points = points_of(&picture.front);
        (picture, as_found(contour, points, poisson))
    } else {
        // The crack as it was found is the one that is shown.
        let mut first: Option<CrackResult> = None;
        let mut solve = |contour: &Contour| -> Result<Vec<FrontPoint>, AnalysisError> {
            let crack = opening.at(contour);
            let r = compute_crack_on(&case.structure, on, &case.loads, &crack, watch)?;
            let points = points_of(&r.front);
            if first.is_none() {
                first = Some(r);
            }
            Ok(points)
        };
        let history = if s.is_on("repeats") {
            // Right through the wall there is no shallow crack.
            let depth = match flat {
                Flat::Through { .. } => at.thickness,
                _ => s.get("depth"),
            };
            let law = limit::law(&bodies[body], kelvin, depth, s.is_on("held_open"))?;
            let mut steps = Steps {
                most: s.count("steps"),
                far: s.get("step") * smallest,
                turns: s.is_on("turning"),
            };
            let least = metal::least_step(opening.rings) * opening.size;
            if steps.turns && steps.far < least {
                steps.far = least;
                stretched = Some(least);
            }
            let holds = |k: f64| limit.judge(k, s.get("reference")).holds();
            let growing = Growing::steady(law, s.get("ratio"));
            follow(contour, &growing, steps, poisson, &holds, &mut solve)?
        } else if metal(&s) == "tears" {
            let own = metal::tearing(&s, &opening, contour.clone(), &mut solve)?;
            slowly = Some(own);
            let points = first.as_ref().map(|r| points_of(&r.front));
            as_found(contour, points.unwrap_or_default(), poisson)
        } else {
            let points = solve(&contour)?;
            as_found(contour, points, poisson)
        };
        let r = first.ok_or(AnalysisError::BadInput("the crack"))?;
        (picture(&of, body, r), history)
    };
    if !history.steps[0].largest.is_finite() {
        return Err(CrackError::NoNumber.into());
    }
    let found = Found {
        s: &s,
        limit,
        place: &at,
        poisson,
        front: &picture.front,
        area: picture.area,
        history: &history,
        rising: rising.as_ref(),
        slowly: slowly.as_ref(),
        stretched,
    };
    let said = match opening.pressure > 0.0 {
        true => opened(found.values(), opening.pressure, s.is_on("repeats")),
        false => under_pressure(found.values(), job.a, job.study, inside),
    };
    Ok(Computed {
        values: Values::Form(said),
        elements: picture.elements,
        parts: picture.parts,
        fields: picture.fields,
        meshes: Vec::new(),
    })
}

#[cfg(test)]
mod tests;
