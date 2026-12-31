// SPDX-License-Identifier: AGPL-3.0-or-later
//! Room Sound study (docs/design/sound.md, "At given frequencies"): the loads
//! of the study become the borders and sources of a room. One wave that comes
//! in and one endless pipe make it a silencer, and its transmission loss is
//! worked out as well.

mod help;
mod outcome;
mod window;

pub(in crate::forms) use window::WINDOW;

use super::narrow;
use super::room::{faces_of, not_there, placed, Enclosed, Placed};
use super::{asked, medium, PASCAL};
use crate::analysis::{
    Settings, ROOM_ABSORBER, ROOM_ENDLESS, ROOM_MICROPHONE, ROOM_OPENING, ROOM_POINT_SOURCE,
    ROOM_SOUND, ROOM_SOURCE,
};
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use kangal_analysis::sound::{sound_error, space_of};
use kangal_analysis::{AnalysisError, Meshed, Stage, Watch};
use kangal_sound::levels::thirds;
use kangal_sound::silencer::Ends;
use kangal_sound::{c64, Border, Medium, Moving, Room, Source, Space, Wall};
use outcome::Found;

struct RoomSoundEngine;

/// cm³ in mm³.
const CUBIC_CM: f64 = 1e3;
/// Parabolic elements in the shortest wave. Four are good, counted over the
/// longest edge, which can be half again as long as the size asked for.
const PER_WAVE: f64 = 6.0;

/// What the study has on its walls and in its space.
struct Given {
    sources: Vec<Placed>,
    points: Vec<Placed>,
    absorbers: Vec<Placed>,
    openings: Vec<Placed>,
    endless: Vec<Placed>,
    microphones: Vec<Placed>,
}

fn is_wave(p: &Placed) -> bool {
    p.settings.chosen("moving") == "wave"
}

impl Given {
    fn of(job: &Job, bodies: &[BodyOf]) -> Given {
        let of = |form| placed(job, bodies, form);
        Given {
            sources: of(&ROOM_SOURCE),
            points: of(&ROOM_POINT_SOURCE),
            absorbers: of(&ROOM_ABSORBER),
            openings: of(&ROOM_OPENING),
            endless: of(&ROOM_ENDLESS),
            microphones: of(&ROOM_MICROPHONE),
        }
    }

    /// The faces whose holes end the space: a wave comes in through one, too.
    fn holes(&self) -> Vec<super::room::Picked> {
        let waves = self.sources.iter().filter(|s| is_wave(s));
        faces_of(self.openings.iter().chain(&self.endless).chain(waves))
    }

    /// Is it one wave in and one pipe out?
    fn is_silencer(&self) -> bool {
        self.points.is_empty()
            && self.endless.len() == 1
            && matches!(&self.sources[..], [one] if is_wave(one))
    }
}

/// The sides of the elements a load stands on.
struct Sides<'a> {
    enclosed: &'a Enclosed,
    meshed: &'a Meshed,
}

impl Sides<'_> {
    fn of(&self, p: &Placed) -> Result<Vec<(u32, u8)>, AnalysisError> {
        let own = self.enclosed.sides(self.meshed, &p.faces);
        match own.is_empty() {
            true => Err(not_there(&p.name)),
            false => Ok(own),
        }
    }
}

/// `size` with the phase of the load.
fn turned(p: &Placed, size: f64) -> c64 {
    c64::from_polar(size, p.settings.get("phase"))
}

/// `of`: the settings of the study, which say what the sound runs through.
fn wall_of(s: &Settings, of: &Settings) -> Result<Wall, AnalysisError> {
    Ok(match s.chosen("given") {
        "sheet" => narrow::sheet(s, narrow::gas(of)?),
        "wool" => narrow::wool_on_wall(s, narrow::gas(of)?),
        "share" => Wall::Share(s.get("share")),
        "porous" => Wall::Porous {
            resistivity: s.get("resistivity"),
            thickness: s.get("thickness"),
        },
        _ => Wall::Impedance {
            re: s.get("resistance"),
            im: s.get("reactance"),
        },
    })
}

/// The room, and what each of its borders is called. The endless pipe of a
/// silencer is left to [`Ends`], as its last border.
fn room_of(
    given: &Given,
    sides: &Sides,
    s: &Settings,
) -> Result<(Room, Vec<String>), AnalysisError> {
    let mut room = Room {
        filling: narrow::filling(s)?,
        ..Room::default()
    };
    let mut names = Vec::new();
    let mut border = |p: &Placed, wall: Wall| -> Result<(), AnalysisError> {
        let faces = sides.of(p)?;
        names.push(p.name.clone());
        room.borders.push(Border { faces, wall });
        Ok(())
    };
    for p in &given.absorbers {
        border(p, wall_of(&p.settings, s)?)?;
    }
    for p in &given.openings {
        match p.settings.chosen("end") {
            "lid" => {}
            end => border(
                p,
                Wall::Mouth {
                    flanged: end == "wall",
                },
            )?,
        }
    }
    for p in given.endless.iter().filter(|_| !given.is_silencer()) {
        border(p, Wall::Endless)?;
    }
    if given.is_silencer() {
        names.extend(given.endless.iter().map(|p| p.name.clone()));
        return Ok((room, names));
    }
    for p in &given.sources {
        let faces = sides.of(p)?;
        room.sources.push(Source::steady(match is_wave(p) {
            true => Moving::Wave {
                faces,
                pressure: turned(p, PASCAL * p.settings.get("pressure")),
            },
            false => Moving::Wall {
                faces,
                velocity: turned(p, p.settings.get("velocity")),
            },
        }));
    }
    for p in &given.points {
        room.sources.push(Source::steady(Moving::Point {
            at: p.place(),
            flow: turned(p, CUBIC_CM * p.settings.get("flow")),
        }));
    }
    Ok((room, names))
}

/// The frequencies asked for, rising.
pub(super) fn frequencies(s: &Settings) -> Result<Vec<f64>, AnalysisError> {
    let [from, to] = ["from", "to"].map(|id| s.get(id));
    let refuse = |why: &str| Err(AnalysisError::Condition(why.into()));
    if from >= to {
        return refuse("the highest frequency must lie above the lowest one");
    }
    if s.chosen("spacing") == "thirds" {
        let all: Vec<f64> = thirds(from, to).iter().map(|b| b.middle).collect();
        return match all.is_empty() {
            true => refuse("no band of a third of an octave has its middle in this range"),
            false => Ok(all),
        };
    }
    let steps = s.count("steps");
    let step = |i: usize| from + (to - from) * i as f64 / (steps - 1) as f64;
    Ok((0..steps).map(step).collect())
}

/// The weights of the pressures at the nodes in that at each microphone.
fn heard(space: &Space, all: &[Placed]) -> Result<Vec<(String, Vec<(u32, f64)>)>, AnalysisError> {
    let of = |p: &Placed| match space.at(p.place()) {
        Ok(weights) => Ok((p.name.clone(), weights)),
        Err(e) => Err(AnalysisError::Condition(format!("{}: {e}", p.name))),
    };
    all.iter().map(of).collect()
}

fn filling(s: &Settings) -> Medium {
    Medium {
        loss: s.get("loss"),
        ..medium(s)
    }
}

impl OnBodies for RoomSoundEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = asked(job.study, &ROOM_SOUND)?;
        let frequencies = frequencies(&s)?;
        let highest = *frequencies.last().expect("there is one at least");
        let medium = filling(&s);
        let given = Given::of(job, bodies);
        let enclosed = Enclosed::of(bodies, s.chosen("space") == "inside", &given.holes())?;
        let size = match s.get("elements") {
            own if own > 0.0 => own,
            _ => enclosed.affordable(medium.speed / (PER_WAVE * highest))?,
        };
        let meshed = enclosed.mesh(size, watch)?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let space = space_of(&meshed, medium, &watch.stopped)?;
        let sides = Sides {
            enclosed: &enclosed,
            meshed: &meshed,
        };
        let (room, names) = room_of(&given, &sides, &s)?;
        let filling = room.filling;
        // Of which borders the law is not trusted at all frequencies.
        let is_known = |b: &Border| frequencies.iter().all(|f| b.wall.is_known(*f));
        let doubted = room
            .borders
            .iter()
            .zip(&names)
            .filter(|(b, _)| !is_known(b));
        let doubted: Vec<String> = doubted.map(|(_, name)| name.clone()).collect();
        let heard = heard(&space, &given.microphones)?;
        let (sound, passed, scale) = if given.is_silencer() {
            let (source, end) = (&given.sources[0], &given.endless[0]);
            let ends = Ends {
                inlet: sides.of(source)?,
                outlet: sides.of(end)?,
            };
            let made = ends.transmission(&space, room, &frequencies, &watch.stopped);
            let (passed, sound) = made.map_err(sound_error)?;
            // It is worked out for a wave of pressure 1.
            let scale = turned(source, PASCAL * source.settings.get("pressure"));
            (sound, Some(passed), scale)
        } else {
            let sound = room.solve(&space, &frequencies, &watch.stopped);
            (sound.map_err(sound_error)?, None, c64::new(1.0, 0.0))
        };
        let found = Found {
            in_air: s.chosen("medium") == "air",
            weighted: s.is_on("weighted"),
            pictures: s.count("pictures"),
            fineness: space.fineness,
            volume: space.volume,
            medium,
            sound,
            passed,
            scale,
            names,
            heard,
            filling,
            doubted,
        };
        Ok(found.computed(meshed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn frequencies_are_even_or_the_middles_of_bands() {
        let set = |all: &[(&str, f64)]| {
            let usual = Filled::usual(&ROOM_SOUND);
            let own = all.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
            frequencies(&own.settings)
        };
        let even = set(&[("from", 100.0), ("to", 200.0), ("steps", 5.0)]).unwrap();
        assert_eq!(even, [100.0, 125.0, 150.0, 175.0, 200.0]);
        let bands = set(&[("from", 100.0), ("to", 200.0), ("spacing", 1.0)]).unwrap();
        assert_eq!(bands.len(), 4);
        assert!(set(&[("from", 200.0), ("to", 100.0)]).is_err());
    }
}
