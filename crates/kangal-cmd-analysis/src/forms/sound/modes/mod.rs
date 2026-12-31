// SPDX-License-Identifier: AGPL-3.0-or-later
//! Room Resonances study (docs/design/sound.md, "Resonances"): the space is
//! meshed by itself, and once more when its elements turn out too large for
//! the highest resonance.

mod window;

pub(in crate::forms) use window::WINDOW;

use super::room::{faces_of, placed, Enclosed, Picked};
use super::words::say_fineness;
use super::{asked, medium};
use crate::analysis::{
    FieldValues, FormCell, FormValues, Study, Values, Weight, ROOM_MODES, ROOM_OPENING, SOUND_SHAPE,
};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use kangal_analysis::sound::{sound_error, space_of};
use kangal_analysis::structure::skin_of;
use kangal_analysis::{AnalysisError, MeshSpec, Meshed, Stage, Watch};
use kangal_sound::{resonances, Fineness, Medium, Resonance};
use std::sync::Arc;

struct RoomModesEngine;

/// The meshes that are tried when the user leaves the size to the program.
const ROUNDS: usize = 2;
/// The longest edge of a mesh stays under the size asked for by this part.
const SURELY: f64 = 0.9;

/// The holes of the space, and which of them are open.
struct Holes {
    all: Vec<Picked>,
    open: Vec<Picked>,
}

/// What came out on one mesh.
struct Found {
    meshed: Meshed,
    modes: Vec<Resonance>,
    fineness: Fineness,
    volume: f64,
}

fn found(
    room: &Enclosed,
    size: f64,
    medium: Medium,
    (holes, count): (&Holes, usize),
    watch: &mut Watch,
) -> Result<Found, AnalysisError> {
    let meshed = room.mesh(size, watch)?;
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let space = space_of(&meshed, medium, &watch.stopped)?;
    let open = space.nodes_on(&room.sides(&meshed, &holes.open));
    if open.is_empty() && !holes.open.is_empty() {
        let why = "a face of a Room Opening does not end the space";
        return Err(AnalysisError::Condition(why.into()));
    }
    let modes = resonances(&space, &open, count, &watch.stopped).map_err(sound_error)?;
    let (fineness, volume) = (space.fineness, space.volume);
    Ok(Found {
        meshed,
        modes,
        fineness,
        volume,
    })
}

fn computed(found: Found, medium: Medium, holes: &Holes) -> Computed {
    let Found {
        meshed,
        modes,
        fineness,
        volume,
    } = found;
    let frequencies: Vec<f64> = modes.iter().map(|m| m.frequency).collect();
    let row = |(i, m): (usize, &Resonance)| {
        vec![
            FormCell::from((i + 1) as f64),
            FormCell::from(m.frequency),
            FormCell::from(medium.speed / m.frequency),
            FormCell::from(m.per_wave),
        ]
    };
    let highest = frequencies.last().copied().unwrap_or(0.0);
    let values = FormValues::of(&ROOM_MODES)
        .number("lowest", frequencies.first().copied().unwrap_or(f64::NAN))
        .numbers("frequencies", frequencies)
        .number("volume", volume)
        .number("speed", medium.speed)
        .table("resonances", modes.iter().enumerate().map(row).collect());
    let mut values = say_fineness(values, &fineness, medium.speed, highest);
    if !holes.open.is_empty() {
        let text = "At an open hole the pressure is taken as zero. In truth the air just outside \
                    swings along, as if the space went on for 0.6 of the radius of the hole \
                    (0.85 when it lies in a wide wall): the true frequencies are a little lower.";
        values = values.say(Weight::Note, text);
    }
    let drawn = skin_of(&[&meshed]);
    let step = |m: Resonance| Step {
        at: m.frequency,
        forms: vec![FieldValues::plain(&SOUND_SHAPE, m.pressure)],
        ..Step::default()
    };
    Computed {
        values: Values::Form(values),
        fields: Fields {
            skin: Arc::new(Skin {
                nodes: drawn.nodes,
                triangles: drawn.triangles,
                parabolic: true,
                faces: Vec::new(),
            }),
            steps: modes.into_iter().map(step).collect(),
        },
        elements: meshed.elements(),
        meshes: vec![meshed],
        parts: Parts {
            notes: vec!["the space of the sound is shown, not the part".into()],
            ..Parts::default()
        },
    }
}

impl OnBodies for RoomModesEngine {
    fn stages(&self, _study: &Study) -> usize {
        2 * ROUNDS
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = asked(job.study, &ROOM_MODES)?;
        let medium = medium(&s);
        let openings = placed(job, bodies, &ROOM_OPENING);
        let open = openings
            .iter()
            .filter(|o| o.settings.chosen("end") != "lid");
        let holes = Holes {
            all: faces_of(&openings),
            open: faces_of(open),
        };
        let room = Enclosed::of(bodies, s.chosen("space") == "inside", &holes.all)?;
        let given = s.get("elements");
        let mut size = match given > 0.0 {
            true => given,
            false => room.affordable(MeshSpec::of(&room.solid).size)?,
        };
        let count = s.count("count");
        let mut made = found(&room, size, medium, (&holes, count), watch)?;
        for _ in 1..ROUNDS {
            let highest = made.modes.last().map_or(0.0, |m| m.frequency);
            let wanted = SURELY * made.fineness.size_for(highest.max(1e-9), medium.speed);
            if given > 0.0 || made.fineness.longest <= wanted / SURELY {
                break;
            }
            let finer = room.affordable(size * wanted / made.fineness.longest)?;
            if finer >= SURELY * size {
                break;
            }
            size = finer;
            made = found(&room, size, medium, (&holes, count), watch)?;
        }
        Ok(computed(made, medium, &holes))
    }
}
