// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the document asks of the two fluids, as a case of `kangal_analysis::flow`.

use crate::analysis::{Load, Settings, FREE_INLET, FREE_LEVEL, FREE_OPENING, LIQUID_BODY};
use crate::engines::{unused_sizes, BodyOf, Job, Sizes};
use crate::forms::particles::places::faces_of;
use crate::forms::particles::scene::{loads_of, times};
use crate::forms::particles::{refuse, PA};
use glam::DVec3;
use kangal_analysis::flow::{
    Cells, Cushion, Fluent, FreeCase, FreeDoes, FreeEnd, Moves, Tension, Wave,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::AnalysisError;
use std::collections::BTreeSet;

/// l/min to m³/s, mPa·s to Pa·s, mN/m to N/m.
const LITRES: f64 = 1.0 / 60_000.0;
const MILLI: f64 = 1e-3;
/// How gas gives way that has no time to give its heat away (gases of two atoms, air).
const QUICK: f64 = 1.4;

pub(super) struct Asked<'a> {
    pub case: FreeCase<'a>,
    /// The numbers of the bodies that are walls, in the order of the case.
    pub kept: Vec<usize>,
    /// The names of the inlets and openings, in the order of the case.
    pub ends: Vec<String>,
    pub notes: Vec<String>,
}

fn moves(s: &Settings) -> Moves {
    let along = DVec3::AXES[s.count("along").min(2)];
    match s.chosen("moves") {
        "shaken" => Moves::Shaken {
            way: along * s.get("way"),
            frequency: s.get("frequency"),
        },
        "pushed" => Moves::Pushed {
            by: along * s.get("push"),
            lasts: s.get("lasts"),
        },
        _ => Moves::Stands,
    }
}

fn cushion(s: &Settings) -> Option<Cushion> {
    let power = match s.chosen("shut") {
        "quick" => QUICK,
        "slow" => 1.0,
        _ => return None,
    };
    Some(Cushion {
        around: s.get("around") * PA,
        power,
    })
}

fn level(s: &Settings) -> FreeDoes {
    FreeDoes::Level {
        height: s.get("height"),
        swallows: s.is_on("swallows"),
        wave: s.is_on("waves").then(|| Wave {
            height: s.get("crest") * MILLI,
            period: s.get("period"),
        }),
    }
}

fn weight(job: &Job, notes: &mut Vec<String>) -> DVec3 {
    let given = job.study.loads.iter().filter_map(|l| match l.what {
        Load::Acceleration(pull) => Some(DVec3::from(pull)),
        _ => None,
    });
    given.reduce(|a, b| a + b).unwrap_or_else(|| {
        notes.push("the weight acts along -Z: no acceleration is given".into());
        DVec3::NEG_Z * Load::GRAVITY
    })
}

pub(super) fn of<'a>(job: &Job, bodies: &[BodyOf<'a>]) -> Result<Asked<'a>, AnalysisError> {
    const NO_FORM: AnalysisError = AnalysisError::BadInput("the kind of study");
    let s = job.study.kind.form().ok_or(NO_FORM)?.settings;
    let mut notes = Vec::new();
    let mut liquid: BTreeSet<usize> = BTreeSet::new();
    for (load, _) in loads_of(job, LIQUID_BODY) {
        liquid.extend(faces_of(job, bodies, load)?.iter().map(|f| f.0));
    }
    let kept: Vec<usize> = (0..bodies.len()).filter(|b| !liquid.contains(b)).collect();
    if kept.is_empty() {
        return refuse("every body is liquid: none is left to be a wall");
    }
    let is_room = s.is_on("is_room");
    if is_room && kept.len() > 1 {
        return refuse(
            "only one body can be the room itself: leave the others out, or make them Liquid Bodies",
        );
    }
    let (mut ends, mut names) = (Vec::new(), Vec::new());
    for id in [FREE_INLET, FREE_OPENING, FREE_LEVEL] {
        for (load, own) in loads_of(job, id) {
            let mut faces = Vec::new();
            for (body, face) in faces_of(job, bodies, load)? {
                let Some(body) = kept.iter().position(|k| *k == body) else {
                    return refuse(format!(
                        "{}: it stands on a Liquid Body, which is no wall",
                        load.name
                    ));
                };
                faces.push(BodyFace { body, face });
            }
            let does = match id {
                FREE_INLET => {
                    let [from, to] = times(&own);
                    FreeDoes::Enters {
                        volume: own.get("volume") * LITRES,
                        from,
                        to,
                    }
                }
                FREE_LEVEL => level(&own),
                _ => FreeDoes::Open(own.get("pressure") * PA),
            };
            ends.push(FreeEnd { faces, does });
            names.push(load.name.clone());
        }
    }
    let feeds = |e: &FreeEnd| match e.does {
        FreeDoes::Enters { volume, .. } => volume > 0.0,
        FreeDoes::Level { .. } => true,
        FreeDoes::Open(_) => false,
    };
    if s.get("filled") == 0.0 && liquid.is_empty() && !ends.iter().any(feeds) {
        return refuse(
            "there is no liquid: fill the room to some height, add a Liquid Body or a Liquid Inlet",
        );
    }
    let size = s.get("cell_size");
    // The bodies as the case counts them: without the liquid ones.
    let walls: Vec<BodyOf> = kept.iter().map(|b| bodies[*b].clone()).collect();
    let sizes = Sizes::of(job, &walls);
    notes.extend(unused_sizes(job));
    let case = FreeCase {
        bodies: kept.iter().map(|b| &bodies[*b].solid.solid).collect(),
        is_room,
        liquid: Fluent {
            density: s.get("density"),
            viscosity: s.get("viscosity") * MILLI,
        },
        gas: Fluent {
            density: s.get("gas_density"),
            viscosity: s.get("gas_viscosity") * MILLI,
        },
        weight: weight(job, &mut notes),
        moves: moves(&s),
        tension: s.is_on("tension").then(|| Tension {
            strength: s.get("strength") * MILLI,
            angle: s.get("angle"),
        }),
        cushion: cushion(&s),
        sticks: s.is_on("sticks"),
        level: s.get("filled") / 100.0,
        liquids: liquid.iter().map(|b| &bodies[*b].solid.solid).collect(),
        ends,
        cells: Cells {
            size: (size > 0.0).then_some(size),
            finer: match s.chosen("cells") {
                "coarse" => 0.6,
                "fine" => 1.6,
                _ => 1.0,
            },
            at_walls: s.count("at_walls") as u32,
            on_faces: sizes.on_faces,
            within: sizes.within,
            ..Cells::default()
        },
        time: s.get("time"),
        pictures: s.count("pictures"),
    };
    Ok(Asked {
        case,
        kept,
        ends: names,
        notes,
    })
}
