// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the document asks of the grains, as a study of `kangal-particles`.

use super::deep;
use crate::analysis::{Settings, GRAIN_FILL, GRAIN_INFLOW};
use crate::engines::{BodyOf, Job};
use crate::forms::particles::places::{area_of, faces_of, outwards};
use crate::forms::particles::scene::{loads_of, stiffness, times, Scene};
use crate::forms::particles::told::Cost;
use crate::forms::particles::{refuse, why, M, PA};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_particles::grains::{
    self, untied, Grain, Inflow, Kind, Rub, Shape, Study, Stuff, MOST_BALLS,
};
use std::collections::HashMap;

/// So many points the curves over the time have.
const SAMPLES: usize = 200;
/// Grains of a fill start this much further apart than they reach.
const LOOSE: f64 = 1.02;

pub(super) struct Asked {
    pub scene: Scene,
    pub study: Study,
    pub settings: grains::Settings,
    /// Of the case.
    pub given: Settings,
    /// By kind of grain: the load that brings it.
    pub brought_by: Vec<String>,
}

/// The shape of a grain `times` as large as that of the case, m. A fibre is a
/// row of balls that are untied once they have their places.
fn shape(s: &Settings, times: f64) -> Result<Shape, AnalysisError> {
    let across = s.get("size") * times * M;
    match s.chosen("shape") {
        "rod" => Shape::rod(0.5 * across, s.get("length") * times * M).map_err(why),
        "block" => Shape::block(across).map_err(why),
        "stone" => Shape::stone(across).map_err(why),
        "fibre" => {
            let balls = (s.get("length") / s.get("size")).round() as usize;
            if !(2..=MOST_BALLS).contains(&balls) {
                return refuse(format!(
                    "a fibre is 2 to {MOST_BALLS} times as long as it is thick, and this one \
                     {balls} times"
                ));
            }
            Shape::row(0.5 * across, balls).map_err(why)
        }
        "box" => {
            let long = s.get("length") * times * M;
            Shape::sharp(DVec3::new(across, across, long)).map_err(why)
        }
        _ => Ok(Shape::ball(0.5 * across)),
    }
}

/// The grains and what the bodies are made of, and what happens between
/// them. The first one is that of the grains, then come the bodies.
fn stuffs(
    s: &Settings,
    bodies: &[BodyOf],
    notes: &mut Vec<String>,
) -> Result<(Vec<Stuff>, Vec<Vec<Rub>>), AnalysisError> {
    let mut stuffs = vec![Stuff {
        name: "grains".into(),
        young: s.get("young") * PA,
        poisson: s.get("poisson"),
        density: s.get("density"),
    }];
    for b in bodies {
        let Some([young, poisson, density]) = stiffness(b) else {
            return refuse(format!("{} has no material", b.name));
        };
        stuffs.push(Stuff {
            name: b.name.to_owned(),
            young,
            poisson,
            density,
        });
    }
    let own = Rub {
        bounce: s.get("bounce"),
        friction: s.get("friction"),
        rolling: s.get("rolling"),
        sticky: 0.0,
        soft: false,
    };
    let own = deep::holds(s, own, notes);
    let wall = Rub {
        friction: s.get("wall_friction"),
        ..own
    };
    let n = stuffs.len();
    let of = |a: usize| {
        (0..n)
            .map(|b| if a + b == 0 { own } else { wall })
            .collect()
    };
    let rubs = (0..n).map(of).collect();
    Ok((stuffs, rubs))
}

impl Asked {
    pub(super) fn of(job: &Job, bodies: &[BodyOf]) -> Result<Asked, AnalysisError> {
        const NO_FORM: AnalysisError = AnalysisError::BadInput("the kind of study");
        let given = job.study.kind.form().ok_or(NO_FORM)?.settings;
        let s = &given;
        let end = s.get("time");
        let measured_from = s.get("measured");
        if measured_from >= end {
            return refuse("the time measured from lies behind the time followed");
        }
        let coarser = deep::coarser(s);
        let least = s.get("size") * coarser * M;
        let mut scene = Scene::of(job, bodies, s.get("tile"), least, end)?;
        let (stuffs, rubs) = stuffs(s, bodies, &mut scene.notes)?;
        let is_fibre = s.chosen("shape") == "fibre";
        for wall in &mut scene.walls {
            // Behind that of the grains.
            wall.stuff += 1;
        }
        let spread = s.get("spread") / 100.0;
        let mut kinds = Vec::new();
        let mut brought_by = Vec::new();
        let mut kind = |name: &str, own: &Settings| -> Result<usize, AnalysisError> {
            brought_by.push(name.to_owned());
            kinds.push(Kind {
                shape: shape(s, own.get("times") * coarser)?,
                stuff: 0,
                sizes: [1.0 - spread, 1.0 + spread],
            });
            Ok(kinds.len() - 1)
        };
        let mut inflows = Vec::new();
        for (load, own) in loads_of(job, GRAIN_INFLOW) {
            if is_fibre {
                return refuse(format!(
                    "{}: fibres are there from the start only: use Grain Fill",
                    load.name
                ));
            }
            let area = area_of(bodies, &faces_of(job, bodies, load)?);
            let Some(way) = outwards(&area).try_normalize() else {
                return refuse(format!("{}: its faces look every way", load.name));
            };
            let [from, to] = times(&own);
            inflows.push(Inflow {
                name: load.name.clone(),
                kind: kind(&load.name, &own)?,
                area,
                velocity: way * own.get("speed") * M,
                rate: own.get("rate"),
                from,
                to,
                mark: own.count("group") as u32,
            });
        }
        let mut fills = Vec::new();
        for (load, own) in loads_of(job, GRAIN_FILL) {
            let faces = faces_of(job, bodies, load)?;
            fills.push((load, own, faces, kind(&load.name, &own)?));
        }
        let most = s.count("most");
        let more = deep::more(job, bodies, s, &mut scene, inflows.len())?;
        let mut study = Study {
            stuffs,
            rubs,
            kinds,
            walls: scene.walls.clone(),
            start: Vec::new(),
            inflows,
            gravity: scene.gravity,
            room: scene.room,
            end,
            more,
        };
        for (load, own, faces, kind) in fills {
            let by_mass = own.chosen("given") == "mass";
            let reach = study.kinds[kind].shape.reach() * (1.0 + spread) * LOOSE;
            let part = (!by_mass).then(|| own.get("height") / 100.0);
            let places = scene.filled(load, &faces, part, 2.0 * reach, reach, 4 * most)?;
            let places = free_of(&study, places, reach);
            let mass = by_mass.then(|| own.get("mass"));
            let mark = own.count("group") as u32;
            let seed = load.id.wrapping_add(1);
            let mut new = grains::filled(&study, kind, &places, mass, mark, seed);
            for g in &mut new {
                g.temperature = s.get("fill_temperature");
            }
            if by_mass && new.len() == places.len() {
                scene.notes.push(format!(
                    "{}: the vessel is full before all of its mass is in",
                    load.name
                ));
            }
            study.start.extend(new);
        }
        if is_fibre {
            for kind in 0..study.kinds.len() {
                let own = &study.kinds[kind];
                let radius = own.shape.finest();
                let ball = Kind {
                    shape: Shape::ball(radius),
                    ..own.clone()
                };
                study.kinds.push(ball);
                brought_by.push(brought_by[kind].clone());
                let last = study.kinds.len() - 1;
                untied(&mut study, kind, last, deep::bond(s, radius));
            }
        }
        if study.start.len() > most {
            return refuse(format!(
                "{} grains at the start are more than the {most} allowed",
                study.start.len()
            ));
        }
        Ok(Asked {
            scene,
            study,
            settings: grains::Settings {
                frames: s.count("pictures"),
                samples: SAMPLES,
                measured_from,
                most,
                ..grains::Settings::default()
            },
            given,
            brought_by,
        })
    }

    /// So often the grains are followed: walls that wear away are moved in
    /// between.
    pub(super) fn rounds(&self) -> usize {
        match self.given.get("wear_rate") > 0.0 {
            true => self.given.count("rounds").max(1),
            false => 1,
        }
    }

    /// The radius of the usual grain, m.
    pub(super) fn least(&self) -> f64 {
        0.5 * self.given.get("size") * deep::coarser(&self.given) * M
    }

    pub(super) fn cost(&self) -> Cost {
        let e = grains::estimated(&self.study, &self.settings);
        Cost {
            count: e.grains,
            steps: e.steps * self.rounds() as f64,
            step: e.step,
            bytes: e.bytes,
            seconds: e.seconds * self.rounds() as f64,
        }
    }
}

/// Those of `places` where no grain of the start is within reach: a second
/// fill lies on the first.
fn free_of(study: &Study, places: Vec<DVec3>, reach: f64) -> Vec<DVec3> {
    let far = |g: &Grain| study.kinds[g.kind].shape.reach() * g.size;
    let widest = study.start.iter().map(far).fold(0.0, kangal_field::larger) + reach;
    if study.start.is_empty() {
        return places;
    }
    let cell = |p: DVec3| (p / widest).floor().as_i64vec3();
    let mut taken: HashMap<[i64; 3], Vec<&Grain>> = HashMap::new();
    for g in &study.start {
        taken.entry(cell(g.at).to_array()).or_default().push(g);
    }
    let free = |p: &DVec3| {
        let own = cell(*p).to_array();
        (0..27).all(|i| {
            let beside = [i % 3, i / 3 % 3, i / 9];
            let key: [i64; 3] = std::array::from_fn(|k| own[k] + beside[k] - 1);
            let mut near = taken.get(&key).into_iter().flatten();
            near.all(|g| g.at.distance(*p) >= far(g) + reach)
        })
    };
    places.into_iter().filter(free).collect()
}
