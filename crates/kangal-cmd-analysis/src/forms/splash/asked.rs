// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the document asks of the liquid, as a study of `kangal-particles`.

use crate::analysis::{LIQUID_FILL, LIQUID_INFLOW};
use crate::engines::{BodyOf, Job};
use crate::forms::particles::places::{area_of, faces_of, outwards};
use crate::forms::particles::scene::{loads_of, times, Scene};
use crate::forms::particles::told::Cost;
use crate::forms::particles::{refuse, M};
use kangal_analysis::AnalysisError;
use kangal_particles::liquid::{self, Inflow, Liquid, Study};
use kangal_particles::Motion;
use std::collections::HashSet;

/// So many points the curves over the time have.
const SAMPLES: usize = 400;
/// Parcels start at least this part of their size away from walls: a little
/// less than half, which a parcel in a row beside a wall is.
const NEAR: f64 = 0.45;
/// Of the area of an inflow the part that may be lost by not being flat.
const FLAT: f64 = 1e-3;

pub(super) struct Asked {
    pub scene: Scene,
    pub study: Study,
    pub settings: liquid::Settings,
}

impl Asked {
    pub(super) fn of(job: &Job, bodies: &[BodyOf]) -> Result<Asked, AnalysisError> {
        const NO_FORM: AnalysisError = AnalysisError::BadInput("the kind of study");
        let s = job.study.kind.form().ok_or(NO_FORM)?.settings;
        let end = s.get("time");
        let measured_from = s.get("measured");
        if measured_from >= end {
            return refuse("the time measured from lies behind the time followed");
        }
        let spacing = s.get("size") * M;
        let most = s.count("most");
        let scene = Scene::of(job, bodies, s.get("tile"), spacing, end)?;
        if let Some(w) = (scene.walls.iter()).find(|w| matches!(w.motion, Motion::Swings(_))) {
            return refuse(format!(
                "{}: only grains move a part that swings, not a liquid",
                w.name
            ));
        }
        let mut inflows = Vec::new();
        for (load, own) in loads_of(job, LIQUID_INFLOW) {
            let area = area_of(bodies, &faces_of(job, bodies, load)?);
            let square = outwards(&area);
            let of = |t: &[glam::DVec3; 3]| outwards(std::slice::from_ref(t)).length();
            let all: f64 = area.iter().map(of).sum();
            let Some(way) = square
                .try_normalize()
                .filter(|_| square.length() >= (1.0 - FLAT) * all)
            else {
                return refuse(format!(
                    "{}: liquid comes in through flat faces that look one way",
                    load.name
                ));
            };
            let [from, to] = times(&own);
            inflows.push(Inflow {
                name: load.name.clone(),
                area,
                velocity: way * own.get("speed") * M,
                from,
                to,
            });
        }
        let mut start = Vec::new();
        // Two fills of one vessel share the places they have in common.
        let mut taken: HashSet<[i64; 3]> = HashSet::new();
        for (load, own) in loads_of(job, LIQUID_FILL) {
            let faces = faces_of(job, bodies, load)?;
            let part = Some(own.get("height") / 100.0);
            let places = scene.filled(load, &faces, part, spacing, NEAR * spacing, 4 * most)?;
            let cell = |p: &glam::DVec3| (*p / spacing).floor().as_i64vec3().to_array();
            start.extend(places.into_iter().filter(|p| taken.insert(cell(p))));
        }
        if start.len() > most {
            return refuse(format!(
                "{} parcels at the start are more than the {most} allowed: take larger ones",
                start.len()
            ));
        }
        let fastest = s.get("fastest") * M;
        let study = Study {
            liquid: Liquid {
                density: s.get("density"),
                // Of mPa·s.
                viscosity: s.get("viscosity") * 1e-3,
            },
            spacing,
            walls: scene.walls.clone(),
            start,
            inflows,
            gravity: scene.gravity,
            room: scene.room,
            end,
        };
        Ok(Asked {
            scene,
            study,
            settings: liquid::Settings {
                fastest: (fastest > 0.0).then_some(fastest),
                calming: s.get("calming"),
                sticks: s.is_on("sticks"),
                frames: s.count("pictures"),
                samples: SAMPLES,
                measured_from,
                most,
                ..liquid::Settings::default()
            },
        })
    }

    pub(super) fn cost(&self) -> Cost {
        let e = liquid::estimated(&self.study, &self.settings);
        Cost {
            count: e.parcels,
            steps: e.steps,
            step: e.step,
            bytes: e.bytes,
            seconds: e.seconds,
        }
    }
}
