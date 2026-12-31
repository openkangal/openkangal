// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sent Sound study (docs/design/sound.md, "Into the open"): the modes of a
//! Harmonic Response study move the skin, the integral equation of the outside is
//! solved for them at a few frequencies, and the sweep of the Harmonic Response study
//! puts them together at all of its own.

mod help;
mod outcome;
mod window;

pub(in crate::forms) use window::WINDOW;

use super::outside::{carries, middle, surface, Wanted};
use super::room::{placed, united, Enclosed, Placed};
use super::{asked, medium};
use crate::analysis::{Settings, Study, ROOM_MICROPHONE, SENT_SOUND, SOUNDING_FACES, SWINGING};
use crate::analysis_body_meshes::BodyMeshes;
use crate::build::Shape;
use crate::engines::response::{sweep_on_bodies, sweep_on_solid, Sweeping};
use crate::engines::{Job, OnMesh, Outcome};
use glam::DVec3;
use kangal_analysis::sound::{moved_out, sound_error};
use kangal_analysis::{AnalysisError, Meshed, Stage, Watch};
use kangal_response::Complex;
use kangal_sound::radiation::{
    ball, inside, ring, Around, Radiator, Skin, Surface, Swing, Transfer,
};
use kangal_sound::{c64, Medium};
use outcome::{Found, Heard, Seen};

struct SentSoundEngine;

/// Triangles of the skin beyond which the equation takes too long; a finer
/// division of round faces may add some.
const MOST: f64 = 6000.0;
/// The ball around the part: its triangles are cut in four so many times.
const CUTS: usize = 3;
/// Directions around each axis.
const RING: usize = 72;

/// The case it goes on from.
fn source<'a>(job: &Job<'a>) -> Result<&'a Study, AnalysisError> {
    let input = job.study.input(SWINGING);
    let from = input.and_then(|i| job.a.study(i.from));
    from.ok_or(AnalysisError::BadInput("the Harmonic Response study"))
}

fn around(s: &Settings, middle: DVec3) -> Around {
    let hard = match s.chosen("around") {
        "free" => return Around::Free,
        "wall" => return Around::InWall,
        around => around == "floor",
    };
    let axis = DVec3::AXES[s.count("axis")];
    let point = axis * s.get("floor_at");
    // The part is on one side of it.
    let side = if (middle - point).dot(axis) < 0.0 {
        -1.0
    } else {
        1.0
    };
    Around::Plane {
        point: point.to_array(),
        normal: (axis * side).to_array(),
        hard,
    }
}

/// The skin with the size its waves need, and which of its pieces send.
fn skin(
    part: &Enclosed,
    s: &Settings,
    sounding: &[usize],
    (medium, highest): (&Medium, f64),
    stopped: fn() -> bool,
) -> Result<(Surface, Skin, Vec<bool>), AnalysisError> {
    let in_wall = s.chosen("around") == "wall";
    if in_wall && sounding.is_empty() {
        let why = "for a face in a wall, name the face that sends out the sound (Sounding Faces)";
        return Err(AnalysisError::Condition(why.into()));
    }
    let on = |f: usize| !in_wall || sounding.contains(&f);
    let wanted = Wanted {
        size: s.get("elements"),
        highest,
        speed: medium.speed,
        most: MOST,
    };
    let (surface, faces) = surface(part, &wanted, &on, stopped)?;
    let made = Skin::of(&surface, around(s, middle(part))).map_err(sound_error)?;
    let mut moves = vec![true; made.pieces.len()];
    for (piece, face) in made.of_triangle.iter().zip(&faces) {
        if let Some(p) = piece {
            moves[*p as usize] = sounding.is_empty() || sounding.contains(face);
        }
    }
    Ok((surface, made, moves))
}

/// Where the sound is looked at: the microphones, the ball, the three rings.
struct Listening {
    points: Vec<[f64; 3]>,
    /// Of the ball only the triangles that are drawn.
    ball: Surface,
    /// Points of the ball and the rings where there is no sound to ask for.
    hidden: Vec<bool>,
}

fn listening(
    s: &Settings,
    skin: &Skin,
    microphones: &[Placed],
) -> Result<Listening, AnalysisError> {
    let refuse = |why: String| Err(AnalysisError::Condition(why));
    let distance = s.get("distance");
    if distance <= 1.05 * skin.radius {
        return refuse(format!(
            "the ball the sound is shown on must hold the part: its radius has to be more than \
             {:.1} mm",
            1.05 * skin.radius
        ));
    }
    let mut points: Vec<[f64; 3]> = microphones.iter().map(Placed::place).collect();
    if let Some(i) = inside(skin, &points).iter().position(|i| *i) {
        return refuse(format!(
            "{} is inside the part or behind the floor or wall",
            microphones[i].name
        ));
    }
    let mut ball = ball(skin.centre, distance, CUTS);
    let first = points.len();
    points.extend(&ball.points);
    let axes = [
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ];
    let axes = axes.into_iter().chain([([0.0, 1.0, 0.0], [0.0, 0.0, 1.0])]);
    for (axis, start) in axes {
        let all = ring(axis, start, RING).unwrap_or_default();
        let at = |d: [f64; 3]| [0, 1, 2].map(|k| skin.centre[k] + distance * d[k]);
        points.extend(all.into_iter().map(at));
    }
    let hidden = inside(skin, &points[first..]);
    let Surface {
        points: places,
        triangles,
    } = &mut ball;
    triangles.retain(|t| {
        let corners = t.map(|i| i as usize);
        let ahead = |k: usize| {
            let each = corners.iter().map(|c| places[*c][k] - skin.centre[k]);
            each.sum::<f64>()
        };
        // An eighth is left out: through it the part is seen.
        let window = ahead(0) > 0.0 && ahead(1) < 0.0 && ahead(2) > 0.0;
        !window && corners.iter().all(|c| !hidden[*c])
    });
    Ok(Listening {
        points,
        ball,
        hidden,
    })
}

fn compute(
    job: &Job,
    part: &Enclosed,
    sweep: Sweeping,
    meshed: &[&Meshed],
    (sounding, microphones): (Vec<usize>, Vec<Placed>),
    watch: &mut Watch,
) -> Outcome {
    let s = asked(job.study, &SENT_SOUND)?;
    let medium = medium(&s);
    let [from, highest] = sweep.range();
    // Lower down the outside changes no more.
    let lowest = from.max(1e-3 * highest);
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let (surface, skin, moves) = skin(part, &s, &sounding, (&medium, highest), watch.stopped)?;
    let mut patterns = moved_out(meshed, &sweep.basis.displacement(), &skin)?;
    for p in &mut patterns {
        for (p, moves) in p.iter_mut().zip(&moves) {
            *p *= f64::from(u8::from(*moves));
        }
    }
    let at = listening(&s, &skin, &microphones)?;
    let range = [lowest, highest];
    let transfer = Transfer::of(&skin, &medium, &patterns, &at.points, range, &watch.stopped);
    let transfer = transfer.map_err(sound_error)?;
    let own = &sweep.basis.frequencies;
    let wet = s.is_on("pushed").then(|| transfer.natural(own));
    let wet = wet.transpose().map_err(sound_error)?;
    let mut frequencies = sweep.frequencies(wet.as_deref())?;
    frequencies.retain(|f| *f >= lowest);
    let number = |w: &Complex| c64::new(w.re, w.im);
    let weights = sweep.weights(&frequencies, &watch.stopped)?;
    let swing = |(f, w): (&f64, &Vec<Complex>)| -> Result<Swing, AnalysisError> {
        let dry = Swing {
            frequency: *f,
            weights: w.iter().map(number).collect(),
        };
        if wet.is_none() {
            return Ok(dry);
        }
        let gives: Vec<c64> = sweep.gives(*f).iter().map(number).collect();
        transfer.pushed(&dry, &gives).map_err(sound_error)
    };
    let swings = frequencies.iter().zip(&weights).map(swing);
    let swings: Vec<Swing> = swings.collect::<Result<_, _>>()?;
    let heard = |w: &Swing| -> Result<Heard, AnalysisError> {
        if (watch.stopped)() {
            return Err(AnalysisError::Stopped);
        }
        let points = transfer.at(w).map_err(sound_error)?;
        Ok(Heard {
            frequency: w.frequency,
            power: transfer.power(w).map_err(sound_error)?,
            points: points.iter().map(|p| p.norm()).collect(),
        })
    };
    let all: Vec<Heard> = swings.iter().map(heard).collect::<Result<_, _>>()?;
    let skin = &skin;
    // The pressure on the skin itself, at the frequencies of the pictures.
    let on_skin = |i: usize| -> Result<Radiator, AnalysisError> {
        let w = &swings[i];
        let turn = c64::new(0.0, std::f64::consts::TAU * w.frequency);
        let of = |piece: usize| {
            let each = w.weights.iter().zip(&patterns);
            let sum = each.fold(c64::default(), |sum, (w, p)| sum + *w * p[piece]);
            sum * turn
        };
        let velocity = (0..skin.pieces.len()).map(of).collect();
        Radiator::of(skin, medium, velocity, w.frequency, &watch.stopped).map_err(sound_error)
    };
    let found = Found {
        in_air: s.chosen("medium") == "air",
        weighted: s.is_on("weighted"),
        pictures: s.count("pictures"),
        carries: carries(skin, &medium),
        doubt: transfer.doubt,
        is_enough: sweep.is_enough,
        lowest_natural: (own.first().copied(), wet.and_then(|w| w.first().copied())),
        notes: sweep.notes.clone(),
        surface: &surface,
        skin,
        seen: Seen {
            microphones: microphones.iter().map(|m| m.name.clone()).collect(),
            ball: at.ball,
            hidden: at.hidden,
            ring: RING,
        },
        all,
    };
    found.computed(on_skin)
}

impl OnMesh for SentSoundEngine {
    /// As the Harmonic Response study, and the sound.
    fn stages(&self, _study: &Study) -> usize {
        5
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let sweep = sweep_on_solid(job, source(job)?, solid, meshed, watch)?;
        let part = united(&job.bodies()?)?;
        let on = given(job, &part)?;
        let mut out = compute(job, &part, sweep, &[meshed], on, watch)?;
        out.elements = meshed.elements();
        Ok(out)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let (sweep, made) = sweep_on_bodies(job, source(job)?, meshes, watch)?;
        let part = united(&job.bodies()?)?;
        let on = given(job, &part)?;
        let meshed: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        let mut out = compute(job, &part, sweep, &meshed, on, watch)?;
        out.elements = meshed.iter().map(|m| m.elements()).sum();
        Ok(out)
    }
}

/// The faces of `part` that send out sound (none: all), and the microphones.
fn given(job: &Job, part: &Enclosed) -> Result<(Vec<usize>, Vec<Placed>), AnalysisError> {
    let bodies = job.bodies()?;
    let mut faces = Vec::new();
    for p in placed(job, &bodies, &SOUNDING_FACES) {
        let own = part.on(&p.faces);
        if own.is_empty() {
            let why = format!("the faces of {} are not on the outside", p.name);
            return Err(AnalysisError::Condition(why));
        }
        faces.extend(own);
    }
    Ok((faces, placed(job, &bodies, &ROOM_MICROPHONE)))
}
