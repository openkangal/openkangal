// SPDX-License-Identifier: AGPL-3.0-or-later
//! Light Path study (docs/design/optics.md, "Light Path"): the bodies on
//! the axis become surfaces of a lens, rays go through them, and what comes
//! out is told.

pub(super) mod axis;
mod by_laser;
mod errors;
mod found;
mod links;
mod mounts;
mod outcome;
mod over_field;
mod text;
mod window;

pub(in crate::forms) use window::WINDOW;

use super::asked;
use super::given::{condition, finishes, placed, refused};
use crate::analysis::{Settings, LIGHT_IN, LIGHT_PATH, LIGHT_STOP};
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use found::Found;
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_optics::lens::{best_focus, even_places, width_for, Beam, Bundle, Sight, Wave};

struct PathEngine;

/// More rays in a spot than this say no more.
const MOST_WAVE_RINGS: usize = 24;

/// What the study asks for, in the units of the light.
struct Asked {
    beam: Beam,
    /// Wavelengths, the main one first.
    nm: Vec<f64>,
    /// How much each of them counts.
    weights: Vec<f64>,
    /// Of the points of the object that are looked at, from the axis on.
    angles: Vec<f64>,
    rings: usize,
}

impl Asked {
    fn of(s: &Settings, light: &Settings) -> Asked {
        let mut nm = vec![s.get("main")];
        let mut weights = vec![1.0];
        if s.is_on("colours") {
            nm.extend(["short", "long"].map(|id| s.get(id)));
            weights.extend(["weight_short", "weight_long"].map(|id| s.get(id)));
        }
        let (field, count) = (light.get("field"), s.count("fields"));
        let angles = if field > 0.0 && count > 1 {
            let part = |k: usize| field * k as f64 / (count - 1) as f64;
            (0..count).map(part).collect()
        } else {
            vec![0.0]
        };
        Asked {
            beam: Beam {
                width: light.get("width"),
                distance: match light.chosen("object") {
                    "near" => light.get("distance"),
                    _ => f64::INFINITY,
                },
            },
            nm,
            weights,
            angles,
            rings: s.count("rings"),
        }
    }
}

/// The light at the image.
struct Seen {
    /// The plane it is looked at in, along the axis.
    plane: f64,
    /// For each angle.
    bundles: Vec<Bundle>,
    /// For each angle the wave of each colour that has one.
    waves: Vec<Vec<Wave>>,
}

fn seen(asked: &Asked, found: &Found, sight: &Sight, s: &Settings) -> Result<Seen, AnalysisError> {
    let places = even_places(asked.rings);
    let of = |a: &f64| sight.bundle(*a, &places);
    let bundles: Vec<Bundle> = asked.angles.iter().map(of).collect();
    if bundles[0].ends.len() < 3 {
        return Err(condition(
            "no light comes through on the axis: look at the stop, the width of the beam and the order of the surfaces",
        ));
    }
    let plane = match s.chosen("plane") {
        "best" => {
            let seen: Vec<Bundle> = (bundles.iter())
                .filter(|b| b.ends.len() >= 3)
                .cloned()
                .collect();
            best_focus(&seen).map_err(refused)?
        }
        "axis" => sight.first.image,
        _ => found.behind(s.get("behind")),
    };
    if !plane.is_finite() {
        return Err(condition(
            "the light comes together nowhere: give the plane yourself",
        ));
    }
    let places = even_places(asked.rings.min(MOST_WAVE_RINGS));
    let wave = |a: &f64| {
        let colours = 0..asked.nm.len();
        colours
            .filter_map(|k| sight.wave(*a, k, plane, &places).ok())
            .collect()
    };
    Ok(Seen {
        plane,
        bundles,
        waves: asked.angles.iter().map(wave).collect(),
    })
}

impl OnBodies for PathEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = asked(job.study, &LIGHT_PATH)?;
        let lights = placed(job, bodies, &LIGHT_IN);
        let light = lights
            .iter()
            .find(|l| !l.faces.is_empty())
            .ok_or_else(|| condition("no Light In stands on a face"))?;
        let mut asked = Asked::of(&s, &light.settings);
        let finishes = finishes(job, bodies)?;
        let mut found = found::found(job, bodies, light.faces[0], &finishes)?;
        if lights.len() > 1 || light.faces.len() > 1 {
            let note = format!("only the first face of {} counts", light.name);
            found.notes.push(note);
        }
        let stops = placed(job, bodies, &LIGHT_STOP);
        let bent = links::bend(&mut found, job, bodies)?;
        let warm = links::warm(&mut found, job, bodies, asked.nm[0])?;
        found.put_stop(&stops, bodies, asked.beam.distance, asked.nm[0])?;
        let wanted = light.settings.get("f_number");
        if wanted > 0.0 {
            let distance = asked.beam.distance;
            let width = width_for(&found.system, distance, asked.nm[0], wanted);
            asked.beam.width = width.map_err(refused)?;
        }
        let given = s.chosen("plane") == "given";
        let plane = given.then(|| found.behind(s.get("behind")));
        found.put_mounts(job, bodies, &asked.beam, asked.nm[0], plane)?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let sight = Sight::new(&found.system, asked.beam, &asked.nm)
            .and_then(|s| s.weighted(&asked.weights))
            .map_err(refused)?;
        let seen = seen(&asked, &found, &sight, &s)?;
        if (watch.stopped)() {
            return Err(AnalysisError::Stopped);
        }
        let errors = match s.is_on("tolerances") {
            true => Some(errors::looked_at(
                &s,
                &asked,
                &found,
                &seen,
                &watch.stopped,
            )?),
            false => None,
        };
        let told = outcome::Told {
            s: &s,
            asked: &asked,
            found: &found,
            sight: &sight,
            bodies,
            seen: &seen,
            errors: errors.as_ref(),
            linked: [warm, bent],
        };
        told.computed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn angles_go_evenly_from_the_axis_to_the_edge() {
        let study = Filled::usual(&LIGHT_PATH).settings;
        let light = Filled::usual(&LIGHT_IN);
        let axis = Asked::of(&study, &light.settings);
        assert_eq!(axis.angles, [0.0]);
        assert_eq!(axis.nm, [587.56, 486.13, 656.27]);
        assert!(axis.beam.distance.is_infinite());
        let wide = light.with("field", 0.2).unwrap().with("object", 1.0);
        let wide = Asked::of(&study, &wide.unwrap().settings);
        assert_eq!(wide.angles, [0.0, 0.1, 0.2]);
        assert_eq!(wide.beam.distance, 1000.0);
        let study = Filled::usual(&LIGHT_PATH);
        let day = study.with("weight_long", 0.5).unwrap();
        let day = Asked::of(&day.settings, &light.settings);
        assert_eq!(day.weights, [1.0, 1.0, 0.5]);
    }
}
