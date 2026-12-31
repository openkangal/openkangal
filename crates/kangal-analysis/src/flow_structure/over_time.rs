// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow and bodies followed together step by step.
//!
//! In each step the cells are made once, for walls where the last speeds bring them; what
//! the walls push and what they take is agreed upon in full: the flow is computed with the
//! speed of the walls at the end of the step, the bodies under the push of that flow, until
//! both say the same. So a light body in a dense fluid, which would be thrown to and fro
//! when it answered to the push of the step before, stays calm (M. A. Fernández, J.-F.
//! Gerbeau, C. Grandmont, Int. J. Numer. Meth. Engng 69 (2007) 794; the part of the fluid
//! that grows with the acceleration must be in the agreement, the place of the cells need
//! not).

use super::steady::shut;
use super::touch::Touch;
use super::{apart, longest, Against, FlowStructure};
use crate::flow::moved::{told_flow, MovedRoom};
use crate::flow::wet_skin::{lacks, refused};
use crate::flow::{FlowTime, RoomGrid, PER_MM};
use crate::structure::{skin_of, stepped, Skins};
use crate::{AnalysisError, Stage, Watch};
use glam::DVec3;
use kangal_flow::{Agreement, MovingFlow, Options, Sweeps, Volumes};

/// What may be left of the motion of a step, and of the largest displacement so far.
const LEFT_OF_STEP: f64 = 2e-3;
const LEFT_OF_ALL: f64 = 1e-5;
/// Rounds of the flow within a try, at most.
const ROUNDS_A_TRY: usize = 30;

/// The values of a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SwungPoint {
    /// s.
    pub at: f64,
    /// Of the place watched, mm.
    pub place: DVec3,
    /// The largest displacement anywhere, mm.
    pub displacement: f64,
    /// Of the flow on all walls, N.
    pub force: DVec3,
    /// Loss of total pressure, Pa, and what passes, m³/s; zero without openings.
    pub passes: (f64, f64),
    /// How often flow and bodies were asked.
    pub tries: usize,
    /// What was not agreed at the end of it, mm.
    pub left: f64,
}

/// What pictures show of a moment, at the nodes of the bodies.
#[derive(Clone, Debug)]
pub struct SwungMoment {
    pub at: f64,
    pub displacement: Vec<DVec3>,
    /// MPa.
    pub stress: Vec<[f64; 6]>,
    /// Pa.
    pub pressure: Vec<f64>,
    pub shear: Vec<DVec3>,
    pub room: RoomGrid,
}

/// Flow and bodies over time.
pub struct Swung {
    pub points: Vec<SwungPoint>,
    pub moments: Vec<SwungMoment>,
    pub skins: Skins,
    pub elements: usize,
    /// The place watched, as drawn, mm: where the flow at the beginning would bend them most.
    pub watched: DVec3,
    /// Past the bodies as they stand at the beginning.
    pub first: Against,
    /// Steps in which flow and bodies did not agree within the tries.
    pub open: usize,
    pub volumes: Volumes,
    /// The largest part of what passes that a step made or lost.
    pub mass: f64,
    /// Of the bodies, kg.
    pub weight: f64,
    pub notes: Vec<String>,
}

/// Follows both from the steady flow past the bodies at rest, which are let go then.
/// [`Stage::Solve`] comes with each step. `case.rounds`: tries of a step at most.
pub fn over_time(
    case: &FlowStructure,
    time: FlowTime,
    watch: &mut Watch,
) -> Result<Swung, AnalysisError> {
    case.check()?;
    if !(time.runs > 0.0 && time.runs.is_finite()) || time.steps == 0 {
        return Err(AnalysisError::BadInput("how long it runs"));
    }
    let mut notes = Vec::new();
    let mut quiet = Watch {
        stage: &mut |_| true,
        stopped: watch.stopped,
    };
    let stage = &mut *watch.stage;
    stepped(
        case.structure,
        &case.meshed,
        &case.loads,
        &mut quiet,
        &mut notes,
        &mut |bodies, watch, notes| {
            let touch = Touch::new(&case.meshed)?;
            let mut room = MovedRoom::new(&case.flow, watch)?;
            let step = time.runs / time.steps as f64;
            let cell = room.cell() / PER_MM;
            let now = bodies.now();
            let mut x = touch.on_skin(&now);
            room.bend(&|b, p| touch.at(b, p, &x), watch)
                .map_err(|e| shut(e, longest(&x)))?;
            let all: Vec<usize> = (0..case.flow.bodies.len()).collect();
            let missing = room.missing(&room.wet_skin(&all), &all);
            if lacks(missing) {
                return Err(refused(missing, room.cell()));
            }
            let from = match time.from_rest {
                true => None,
                false => Some(room.steady(None, watch)?),
            };
            let first = from.as_ref().map(|f| {
                let out = room.outcome(f);
                Against::of(&out, room.passes(f))
            });
            // The place that would move most.
            let watched = {
                let u = match &from {
                    Some(f) => {
                        let push = touch.push(&touch.pieces(&room, &x), f)?;
                        bodies.at_rest(&push)?
                    }
                    None => now.clone(),
                };
                most_moved(&u, &now)
            };
            let options = Options {
                rounds: ROUNDS_A_TRY,
                tolerance: 1e-5,
                ..Options::default()
            };
            let start = from.as_ref().map(|f| f.as_start());
            let made = MovingFlow::new(room.mesh.clone(), room.case()?, options, step, start);
            let mut flow = made.map_err(told_flow)?;
            let mut agree = Agreement::new(0.5);
            let mut past = vec![x.clone()];
            let mut out = Swung {
                points: Vec::with_capacity(time.steps),
                moments: Vec::new(),
                skins: skin_of(&case.meshed),
                elements: case.meshed.iter().map(|m| m.elements()).sum(),
                watched: touch.places()[watched],
                first: first.unwrap_or_default(),
                open: 0,
                volumes: Volumes::default(),
                mass: 0.0,
                weight: bodies.mass(),
                notes: Vec::new(),
            };
            let mut largest = longest(&x);
            let every = time.steps.div_ceil(time.kept.max(1));
            for n in 1..=time.steps {
                if !stage(Stage::Solve) {
                    return Err(AnalysisError::Stopped);
                }
                let weights = flow.weights();
                let expected = touch.on_skin(&bodies.expected(step));
                room.bend(&|b, p| touch.at(b, p, &expected), watch)
                    .map_err(|e| shut(e, longest(&expected)))?;
                let pieces = touch.pieces(&room, &expected);
                x.clone_from(&expected);
                let mut tries = 0;
                let (found, u, left) = loop {
                    let mut v: Vec<f64> = x.iter().map(|x| weights.0 * x).collect();
                    for (old, w) in past.iter().zip(weights.1) {
                        v.iter_mut().zip(old).for_each(|(v, o)| *v -= w * o);
                    }
                    let speed = |_, at: DVec3| pieces.read(at, &v) * PER_MM;
                    let stopped = watch.stopped;
                    let mut inner = kangal_flow::Watch {
                        stopped: &stopped,
                        round: &mut |_| {},
                    };
                    let found = flow
                        .attempt(&room.mesh, &speed, Sweeps::AsTold, &mut inner)
                        .map_err(told_flow)?;
                    let push = touch.push(&pieces, &found)?;
                    let u = bodies.attempt(weights, &push)?;
                    let wants = touch.on_skin(&u);
                    tries += 1;
                    let left = apart(&wants, &x);
                    largest = f64::max(largest, longest(&wants));
                    let enough = (LEFT_OF_STEP * apart(&wants, &past[0]))
                        .max(LEFT_OF_ALL * largest)
                        .max(1e-6 * cell);
                    if left <= enough {
                        break (found, u, left);
                    }
                    if tries >= case.rounds {
                        out.open += 1;
                        break (found, u, left);
                    }
                    x = agree.next(&x, &wants);
                };
                flow.accept();
                bodies.accept();
                agree.end_step();
                out.mass = out.mass.max(found.mass_error.abs());
                let at = n as f64 * step;
                // Where the bodies are, which is what they are asked from next.
                past.insert(0, touch.on_skin(&u));
                past.truncate(2);
                let moved = |i: usize| DVec3::from_slice(&u[3 * i..]);
                out.points.push(SwungPoint {
                    at,
                    place: moved(watched),
                    displacement: longest(&u),
                    force: found
                        .force(|p| room.whose(p).is_some(), DVec3::ZERO)
                        .total(),
                    passes: room.passes(&found).unwrap_or_default(),
                    tries,
                    left,
                });
                if n % every == 0 || n == time.steps {
                    let (pressure, shear) = touch.on_nodes(&pieces, &found);
                    out.moments.push(SwungMoment {
                        at,
                        displacement: (0..touch.count()).map(moved).collect(),
                        stress: bodies.stress(&u, watch)?,
                        pressure,
                        shear,
                        room: room.moment(at, &found).room,
                    });
                }
            }
            out.volumes = flow.volumes();
            out.notes.append(notes);
            out.notes.extend(room.notes().iter().cloned());
            Ok(out)
        },
    )
}

/// The node whose displacement differs most between the two.
fn most_moved(u: &[f64], from: &[f64]) -> usize {
    let far = |i: usize| {
        DVec3::from_slice(&u[3 * i..]).distance_squared(DVec3::from_slice(&from[3 * i..]))
    };
    (0..u.len() / 3).fold(0, |best, i| if far(i) > far(best) { i } else { best })
}
