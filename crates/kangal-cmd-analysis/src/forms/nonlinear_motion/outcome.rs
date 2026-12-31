// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a motion over time gave, as the numbers, tables, charts and pictures of
//! the study.

use super::On;
use crate::analysis::{FormCell, FormValues, Line, Values, Weight, NONLINEAR_MOTION};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::room_courses::courses;
use crate::engines::{on_faces, Computed, Job, Outcome, Parts};
use glam::DVec3;
use kangal_analysis::structure::nonlinear::motion::{Course, MotionResult, Work};
use kangal_analysis::structure::nonlinear::{Ending, NonlinearStep};
use kangal_analysis::structure::RoomPath;
use kangal_analysis::AnalysisError;
use kangal_field::larger;
use std::sync::Arc;

/// N·mm in a J.
const JOULE: f64 = 1000.0;
/// The steps are too long when they take more of the energy than this.
const ROUGH: f64 = 0.05;
/// Points of a line, about.
const DRAWN: usize = 2000;
const AXES: [&str; 3] = ["X", "Y", "Z"];

/// A kept state in the time.
struct Moment<'a> {
    time: f64,
    step: &'a NonlinearStep,
    speeds: &'a [DVec3],
}

fn most(all: impl Iterator<Item = f64>) -> f64 {
    all.fold(0.0, larger)
}

/// Three lines over the time, one along each axis.
fn along_axes(times: &[f64], all: &[DVec3]) -> Vec<Line> {
    let line = |k: usize| {
        let points = times.iter().zip(all).map(|(t, v)| [*t, v[k]]);
        (AXES[k].to_owned(), points.collect())
    };
    (0..3).map(line).collect()
}

/// Way and speed of the point chosen at every step, or of the node that goes
/// farthest at the kept ones.
fn recorded(r: &MotionResult, moments: &[Moment], every: usize) -> [Vec<Line>; 2] {
    let is_watched = r.points.first().is_some_and(|p| !p.watched.is_empty());
    if is_watched {
        let own: Vec<_> = r.points.iter().step_by(every).collect();
        let times: Vec<f64> = own.iter().map(|p| p.time).collect();
        let way = own
            .iter()
            .map(|p| DVec3::from(r.result.history[p.history].watched[0]));
        let speed = own.iter().map(|p| DVec3::from(p.watched[0]));
        return [
            along_axes(&times, &way.collect::<Vec<_>>()),
            along_axes(&times, &speed.collect::<Vec<_>>()),
        ];
    }
    let mut farthest = (0, 0.0);
    for m in moments {
        for (node, u) in m.step.field.displacement.iter().enumerate() {
            if u.length() > farthest.1 {
                farthest = (node, u.length());
            }
        }
    }
    let times: Vec<f64> = moments.iter().map(|m| m.time).collect();
    let way = moments
        .iter()
        .map(|m| m.step.field.displacement[farthest.0]);
    let speed = moments
        .iter()
        .map(|m| m.speeds.get(farthest.0).copied().unwrap_or(DVec3::ZERO));
    [
        along_axes(&times, &way.collect::<Vec<_>>()),
        along_axes(&times, &speed.collect::<Vec<_>>()),
    ]
}

fn energies(r: &MotionResult, every: usize) -> Vec<Line> {
    let line = |name: &str, of: fn(&Work) -> f64| {
        let own = r.points.iter().step_by(every);
        let points = own.map(|p| [p.time, of(&p.work) / JOULE]);
        (name.to_owned(), points.collect::<Vec<_>>())
    };
    let all = [
        line("Given by start, loads and supports", Work::given),
        line("Motion", |w| w.kinetic),
        line("Elastic strain", |w| w.elastic),
        line("Plastic flow", |w| w.plastic),
        line("Damping", |w| w.damping),
    ];
    // One that stays at 0 says nothing.
    let speaks = |l: &Line| l.1.iter().any(|p| p[1] != 0.0);
    all.into_iter().filter(speaks).collect()
}

/// In the closed rooms, above that outside.
fn pressures(r: &MotionResult) -> Vec<Line> {
    let one = |room: &RoomPath| RoomPath {
        name: room.name.clone(),
        over: r.points.iter().map(|p| room.over[p.history]).collect(),
    };
    let rooms: Vec<RoomPath> = r.result.rooms.iter().map(one).collect();
    let times: Vec<f64> = r.points.iter().map(|p| p.time).collect();
    let all = courses(&rooms, &times).into_iter();
    all.map(|c| (c.name, c.points)).collect()
}

pub(super) fn computed(
    job: &Job,
    on: &On,
    course: &Course,
    r: MotionResult,
    mut notes: Vec<String>,
) -> Outcome {
    let kept = r.result.steps.iter().zip(&r.moving);
    let moments: Vec<Moment> = kept
        .filter_map(|(step, (time, speeds))| {
            Some(Moment {
                time: (*time)?,
                step,
                speeds,
            })
        })
        .collect();
    if moments.is_empty() {
        // The static start gave way.
        let why = match &r.result.ending {
            Ending::Limit(limit) => limit.to_string(),
            _ => "it did not come to its end".into(),
        };
        return Err(AnalysisError::Condition(format!(
            "there is no rest under the loads to begin from: {why}"
        )));
    }
    let plastic = |s: &NonlinearStep| 100.0 * most(s.plastic_strain.iter().copied());
    let rows = moments.iter().map(|m| {
        [
            m.time,
            m.step.field.max_displacement.value,
            m.step.field.max_von_mises.value,
            plastic(m.step),
        ]
        .map(FormCell::from)
        .to_vec()
    });
    let way =
        most((r.points.iter()).map(|p| r.result.history[p.history].largest_displacement.value));
    let stress = most(moments.iter().map(|m| m.step.field.max_von_mises.value));
    let flow = most(moments.iter().map(|m| plastic(m.step)));
    let speeds = moments.iter().flat_map(|m| m.speeds);
    let every = r.points.len().div_ceil(DRAWN).max(1);
    let [ways, own_speeds] = recorded(&r, &moments, every);
    let share = r.balance.share();
    let mut values = FormValues::of(&NONLINEAR_MOTION)
        .number("max_displacement", way)
        .number("max_von_mises", stress)
        .number("plastic_strain", flow)
        .number("max_speed", most(speeds.map(|v| v.length())))
        .number("energy_off", 100.0 * share)
        .number("steps", (r.points.len() - 1) as f64)
        .table("moments", rows.collect())
        .chart("way", ways)
        .chart("speed", own_speeds)
        .chart("energy", energies(&r, every));
    if !r.result.rooms.is_empty() {
        values = values.chart("rooms", pressures(&r));
    }
    if let Ending::Limit(limit) = &r.result.ending {
        let reached = r.points.last().map_or(0.0, |p| p.time);
        let text = format!(
            "It was followed up to {reached:.4} s of {:.4} s: {limit}",
            course.end
        );
        values = values.say(Weight::Critical, text);
    }
    values = match flow > 0.0 {
        true => values.say(
            Weight::Warning,
            format!("The material yields: {flow:.3} % of plastic strain stay."),
        ),
        false => values.say(Weight::Good, "Nothing yields in the states kept."),
    };
    values = match r.doubt() {
        Some(doubt) => values.say(
            if share > ROUGH {
                Weight::Critical
            } else {
                Weight::Warning
            },
            format!("About the steps: {doubt}."),
        ),
        None => values.say(
            Weight::Good,
            "The energies of the motion add up within 1 %.",
        ),
    };
    let doubts = moments[moments.len() - 1].step.verdict.doubts.iter();
    notes.extend(doubts.map(ToString::to_string));
    notes.extend(r.result.notes.iter().cloned());
    let first = &moments[0].step.field;
    let elements = first.elements;
    let skin = Arc::new(Skin {
        nodes: first.nodes.clone(),
        triangles: first.skin.clone(),
        parabolic: job.parabolic(),
        faces: Vec::new(),
    });
    let steps = moments.iter().map(|m| Step {
        at: m.time,
        displacement: m.step.field.displacement.clone(),
        von_mises: m.step.field.von_mises.clone(),
        stress: m.step.field.stress.clone(),
        plastic_strain: m.step.plastic_strain.clone(),
        ..Step::default()
    });
    let steps = steps.collect();
    Ok(Computed {
        values: Values::Form(values),
        elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(on.bodies, &r.result.bodies),
            joints: Vec::new(),
            notes,
        },
        fields: on_faces(Fields { skin, steps }, on.meshes),
    })
}
