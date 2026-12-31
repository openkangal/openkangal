// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the liquid did, as numbers, curves, sentences and pictures.

use super::asked::Asked;
use crate::analysis::{FormValues, Line, Values, Weight, SPLASHING, SPLASH_HARDEST, SPLASH_PUSH};
use crate::analysis::{LIQUID_PRESSURE, LIQUID_SPEED};
use crate::engines::{BodyOf, Computed, Parts};
use crate::forms::particles::drawn::{drawn, pushes, Look, Moment, Seen};
use crate::forms::particles::told::{force_lines, furthest, largest_force, rows, torques, Pushed};
use crate::forms::particles::{M, PA};
use glam::{DQuat, DVec3};
use kangal_particles::liquid::{Outcome, Sample};

/// A liquid squeezed by more than this part has wrong pressures.
const SQUEEZED: f64 = 0.02;
/// The sound has to be so many times as fast as the flow.
const SOUND: f64 = 5.0;
/// The radius of a ball as large as a parcel, by its side.
const ROUND: f64 = 0.62;

/// kg/s that leaves over the time measured, through all outlets or, without
/// one, away from the parts.
fn flow(asked: &Asked, ran: &Outcome) -> Option<f64> {
    let first = usize::from(!asked.scene.outlets.is_empty());
    let from = asked.settings.measured_from;
    let own = ran.samples.iter().filter(|s| s.time >= from);
    let left = |s: &Sample| match first {
        0 => s.left[0],
        _ => s.left.iter().skip(1).sum(),
    };
    let points: Vec<[f64; 2]> = own.map(|s| [s.time, left(s)]).collect();
    let (a, b) = (points.first()?, points.last()?);
    (b[0] > a[0]).then(|| (b[1] - a[1]) / (b[0] - a[0]))
}

/// Heights are along the way against the weight, from the lowest place of the
/// parts on, mm.
fn heights(asked: &Asked, ran: &Outcome) -> Vec<Line> {
    let up = asked.scene.up();
    let points = asked.scene.walls.iter().flat_map(|w| &w.points);
    let bottom = points.map(|p| p.dot(up)).fold(f64::INFINITY, f64::min);
    let bottom = if bottom.is_finite() { bottom } else { 0.0 };
    let line = |name: &str, of: &dyn Fn(&Sample) -> f64| -> Line {
        let there = ran.samples.iter().filter(|s| s.parcels > 0);
        let points = there.map(|s| [s.time, (of(s) - bottom) / M]);
        (name.to_owned(), points.collect())
    };
    vec![
        line("highest", &|s| s.highest),
        line("middle of the liquid", &|s| s.centre.dot(up)),
    ]
}

fn mass_lines(asked: &Asked, ran: &Outcome) -> Vec<Line> {
    let line = |name: &str, of: &dyn Fn(&Sample) -> f64| -> Line {
        let points = ran.samples.iter().map(|s| [s.time, of(s)]);
        (name.to_owned(), points.collect())
    };
    let mut out = vec![line("inside", &|s| s.mass)];
    for (k, i) in asked.study.inflows.iter().enumerate() {
        out.push(line(&format!("came in by {}", i.name), &|s| s.came[k]));
    }
    for (k, name) in asked.scene.outlets.iter().enumerate() {
        let of = |s: &Sample| s.left.get(k + 1).copied().unwrap_or(0.0);
        out.push(line(&format!("left by {name}"), &of));
    }
    out.push(line("fell beside the parts", &|s| s.left[0]));
    out
}

pub(super) fn computed(asked: &Asked, ran: &Outcome, bodies: &[BodyOf]) -> Computed {
    let scene = &asked.scene;
    let walls = &scene.walls;
    let from = asked.settings.measured_from;
    let mean = pushes(&SPLASH_PUSH, walls, &ran.mean);
    let hardest = pushes(&SPLASH_HARDEST, walls, &ran.hardest);
    let samples: Vec<Pushed> = (ran.samples.iter())
        .map(|s| Pushed {
            time: s.time,
            walls: &s.walls,
        })
        .collect();
    let names: Vec<&str> = bodies.iter().map(|b| b.name).collect();
    let forces = force_lines(scene, &names, &samples);
    let driven = torques(scene, &samples, from);
    let table = rows(scene, &ran.mean, &hardest.by_wall(walls), &driven, &|_| {
        Vec::new()
    });
    let heights = heights(asked, ran);
    let highest = heights[0].1.iter().map(|p| p[1]);
    let fastest = ran
        .samples
        .iter()
        .map(|s| s.fastest)
        .fold(0.0, kangal_field::larger);
    let nan = f64::NAN;
    let mut values = FormValues::of(&SPLASHING)
        .number("highest", highest.reduce(f64::max).unwrap_or(nan))
        .number("fastest", fastest / M)
        .number("hardest_push", hardest.most())
        .number("largest_force", largest_force(&forces, from))
        .number("torque", furthest(&driven))
        .number("inside", ran.samples.last().map_or(nan, |s| s.mass))
        .number("flow", flow(asked, ran).unwrap_or(nan))
        .number("squeezed", 100.0 * ran.squeezed)
        .table("parts", table)
        .chart("height", heights)
        .chart("force", forces)
        .chart("mass", mass_lines(asked, ran));
    if ran.squeezed > SQUEEZED || SOUND * fastest > ran.sound {
        values = values.say(
            Weight::Warning,
            format!(
                "The liquid was squeezed by up to {:.1} % and flowed at up to {fastest:.2} m/s: \
                 type a higher fastest flow, or do not trust the pressures.",
                100.0 * ran.squeezed
            ),
        );
    }

    let ball = Look::Balls(vec![(DVec3::ZERO, ROUND * asked.study.spacing)]);
    let moment = |time| Moment { time, turned: &[] };
    let moments: Vec<Moment> = ran.frames.iter().map(|f| moment(f.time)).collect();
    let seen = |k: usize| -> Vec<Seen<2>> {
        let parcel = |p: &kangal_particles::liquid::Seen| Seen {
            id: p.id,
            at: p.at,
            turn: DQuat::IDENTITY,
            shape: 0,
            size: 1.0,
            values: [p.velocity.length() / M, p.pressure / PA],
        };
        ran.frames[k].parcels.iter().map(parcel).collect()
    };
    let ids: Vec<_> = bodies.iter().map(|b| b.id).collect();
    let pictures = drawn(
        scene,
        &ids,
        &[ball],
        &moments,
        &seen,
        [&LIQUID_SPEED, &LIQUID_PRESSURE],
        &[mean, hardest],
    );
    let mut notes = scene.notes.clone();
    notes.push(format!(
        "{} steps of {:.2} \u{b5}s, parcels of {:.3} g",
        ran.steps,
        ran.step * 1e6,
        ran.parcel * 1e3
    ));
    notes.push("surface tension is left out".into());
    notes.extend(pictures.notes);
    let last = pictures.fields.steps.len().saturating_sub(1);
    Computed {
        values: Values::Form(values.first_shown(last)),
        elements: 0,
        meshes: Vec::new(),
        parts: Parts {
            bodies: pictures.bodies,
            joints: Vec::new(),
            notes,
        },
        fields: pictures.fields,
    }
}
