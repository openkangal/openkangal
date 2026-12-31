// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound on a Body study (docs/design/sound.md, "Sound from outside"): waves
//! from far away meet the hard skin of the part; the integral equation of the
//! outside gives what it throws back.

mod outcome;
mod window;

pub(in crate::forms) use window::WINDOW;

use super::levels::Levels;
use super::outside::{carries, surface, Wanted};
use super::room::{placed, united, Placed};
use super::tones::frequencies;
use super::{asked, medium, PASCAL};
use crate::analysis::{Settings, Study, ROOM_MICROPHONE, SOUND_ON_BODY};
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use kangal_analysis::sound::sound_error;
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_sound::radiation::{from_all, inside, waves_needed, Around, Skin, Thrown, Wave};
use kangal_sound::{c64, Medium};
use outcome::{Found, Met};

struct OnBodyEngine;

/// The equation is solved anew at every frequency, so that its skin has fewer
/// triangles than that of a Sent Sound study.
const MOST: f64 = 3000.0;

/// The waves that come at `frequency`; pressures in MPa.
fn waves(s: &Settings, skin: &Skin, medium: &Medium, frequency: f64) -> Vec<Wave> {
    let pressure = PASCAL * s.get("pressure");
    let way = match s.chosen("way") {
        "x" => [1.0, 0.0, 0.0],
        "-x" => [-1.0, 0.0, 0.0],
        "y" => [0.0, 1.0, 0.0],
        "-y" => [0.0, -1.0, 0.0],
        "z" => [0.0, 0.0, 1.0],
        "-z" => [0.0, 0.0, -1.0],
        _ => return from_all(waves_needed(skin.radius, frequency, medium), pressure),
    };
    vec![Wave {
        way,
        pressure: c64::new(pressure, 0.0),
    }]
}

impl OnBodies for OnBodyEngine {
    fn stages(&self, _study: &Study) -> usize {
        2
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = asked(job.study, &SOUND_ON_BODY)?;
        let frequencies = frequencies(&s)?;
        let highest = frequencies.last().copied().unwrap_or(0.0);
        let medium = medium(&s);
        let part = united(bodies)?;
        let wanted = Wanted {
            size: s.get("elements"),
            highest,
            speed: medium.speed,
            most: MOST,
        };
        if !(watch.stage)(Stage::Mesh) {
            return Err(AnalysisError::Stopped);
        }
        let (surface, _) = surface(&part, &wanted, &|_| true, watch.stopped)?;
        let skin = Skin::of(&surface, Around::Free).map_err(sound_error)?;
        let microphones = placed(job, bodies, &ROOM_MICROPHONE);
        let points: Vec<[f64; 3]> = microphones.iter().map(Placed::place).collect();
        if let Some(i) = inside(&skin, &points).iter().position(|i| *i) {
            let why = format!("{} is inside the part", microphones[i].name);
            return Err(AnalysisError::Condition(why));
        }
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let met = |f: &f64| -> Result<Met, AnalysisError> {
            let waves = waves(&s, &skin, &medium, *f);
            let made = Thrown::of(&skin, medium, &waves, *f, &watch.stopped);
            let made = made.map_err(sound_error)?;
            Ok(Met {
                frequency: *f,
                on_skin: made.on_skin(),
                heard: made.at(&points),
            })
        };
        let all: Vec<Met> = frequencies.iter().map(met).collect::<Result<_, _>>()?;
        let found = Found {
            levels: Levels {
                in_air: s.chosen("medium") == "air",
                weighted: s.is_on("weighted"),
            },
            alone: PASCAL * s.get("pressure"),
            carries: carries(&skin, &medium),
            surface: &surface,
            skin: &skin,
            microphones: microphones.into_iter().map(|m| m.name).collect(),
            all,
        };
        Ok(found.computed())
    }
}
