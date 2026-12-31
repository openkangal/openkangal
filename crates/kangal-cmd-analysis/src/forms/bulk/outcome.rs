// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the grains did, as numbers, curves, sentences and pictures.

use super::asked::Asked;
use super::{told, Found};
use crate::analysis::{FormValues, Line, Values, Weight, BULK_FLOW, BULK_HARDEST, BULK_PUSH};
use crate::analysis::{GRAIN_FORCE, GRAIN_GROUP, GRAIN_SPEED, GRAIN_WARMTH, WEAR_DEPTH};
use crate::engines::{BodyOf, Computed, Parts};
use crate::forms::particles::drawn::{drawn, pushes, wear, Look, Moment, Seen};
use crate::forms::particles::told::{force_lines, furthest, rows, torques, Pushed};
use crate::forms::particles::M;
use kangal_particles::grains::{mixed, Outcome, Sample};

/// Deeper overlaps than this part of the radius are no small dents any more.
const DEEP: f64 = 0.05;
/// So much of what should come in may be missing.
const SHORT: f64 = 0.02;

/// kg/s that leaves, over the time measured: through the outlets or, without
/// one, away from the parts.
fn flow(asked: &Asked, ran: &Outcome, from: f64, to: f64) -> Option<f64> {
    let outlets = asked.scene.outlets.len();
    match outlets {
        0 => ran.flow(0, from, to),
        n => (1..=n).map(|k| ran.flow(k, from, to)).sum(),
    }
}

/// Of the grains with `mark` 0 held against the others, over the time.
fn mixing(ran: &Outcome) -> Vec<[f64; 2]> {
    let of = |f: &kangal_particles::grains::Frame| Some([f.time, mixed(f, 0)?]);
    ran.frames.iter().filter_map(of).collect()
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

/// Did it flow, and does nothing leave any more though there is much left?
fn is_stuck(asked: &Asked, ran: &Outcome) -> bool {
    let end = asked.study.end;
    let left = |s: &Sample| s.left.iter().sum::<f64>();
    let Some(last) = ran.samples.last() else {
        return false;
    };
    let late = ran.samples.iter().find(|s| s.time >= 0.8 * end);
    let flowed = left(last) > 0.0;
    let stands = late.is_some_and(|s| left(s) == left(last));
    !asked.scene.outlets.is_empty() && flowed && stands && last.mass > 0.05 * left(last)
}

pub(super) fn computed(asked: &Asked, ran: &Outcome, found: &Found, bodies: &[BodyOf]) -> Computed {
    let (scene, s) = (&asked.scene, &asked.given);
    let walls = &scene.walls;
    let from = asked.settings.measured_from;
    let end = asked.study.end;
    let mean = pushes(&BULK_PUSH, walls, &ran.mean);
    let hardest = pushes(&BULK_HARDEST, walls, &ran.hardest);
    let rate = s.get("wear_rate");
    let worn = wear(&WEAR_DEPTH, walls, &|w, t| found.worn[w][t]);

    let samples: Vec<Pushed> = (ran.samples.iter())
        .map(|s| Pushed {
            time: s.time,
            walls: &s.walls,
        })
        .collect();
    let names: Vec<&str> = bodies.iter().map(|b| b.name).collect();
    let forces = force_lines(scene, &names, &samples);
    let driven = torques(scene, &samples, from);
    let wear_of = worn.by_wall(walls);
    let table = rows(scene, &ran.mean, &hardest.by_wall(walls), &driven, &|w| {
        vec![wear_of[w]]
    });
    let mixing = mixing(ran);
    let nan = f64::NAN;
    let mut values = FormValues::of(&BULK_FLOW)
        .number("flow", flow(asked, ran, from, end).unwrap_or(nan))
        .number("inside", ran.samples.last().map_or(nan, |s| s.mass))
        .number("mean_push", mean.most())
        .number("hardest_push", hardest.most())
        .number("torque", furthest(&driven))
        .number("mixing", mixing.last().map_or(nan, |m| m[1]))
        .number("wear", if rate > 0.0 { worn.most() } else { nan })
        .number("overlap", 100.0 * ran.deepest)
        .table("parts", table)
        .chart("mass", mass_lines(asked, ran))
        .chart("force", forces);
    if !mixing.is_empty() {
        values = values.chart("mixing", vec![("mixing".into(), mixing)]);
    }
    values = told::told(values, asked, ran, found);
    if is_stuck(asked, ran) {
        values = values.say(
            Weight::Critical,
            "Nothing leaves any more though grains are left: they hold each other up over the \
             outlet, or lie where they do not slide.",
        );
    }
    if ran.deepest > DEEP {
        values = values.say(
            Weight::Warning,
            format!(
                "Grains were pressed into each other by {:.0} % of their radius: give them a \
                 higher stiffness.",
                100.0 * ran.deepest
            ),
        );
    }
    let came = ran.samples.last().map_or(&[][..], |s| &s.came);
    for ((i, wanted), came) in asked.study.inflows.iter().zip(&ran.wanted).zip(came) {
        // The last grain waits for the rest of its mass.
        let kind = &asked.study.kinds[i.kind];
        let density = asked.study.stuffs[kind.stuff].density;
        let grain = density * kind.shape.volume() * kind.sizes[1].powi(3);
        if *came < (1.0 - SHORT) * wanted - grain {
            values = values.say(
                Weight::Warning,
                format!(
                    "{}: only {came:.3} kg of {wanted:.3} kg came in: its area is too small or \
                     blocked, or the grains leave it too slowly.",
                    i.name
                ),
            );
        }
    }

    let look = |k: &kangal_particles::grains::Kind| match k.shape.flat() {
        Some(solid) => {
            let (points, triangles) = solid.skin();
            Look::Skin(points, triangles)
        }
        None => Look::Balls(k.shape.balls().iter().map(|b| (b.at, b.radius)).collect()),
    };
    let shapes: Vec<Look> = asked.study.kinds.iter().map(look).collect();
    let moments: Vec<Moment> = (ran.frames.iter())
        .map(|f| Moment {
            time: f.time,
            turned: &f.turned,
        })
        .collect();
    let is_warm = asked.study.more.warm.is_some();
    let seen = |k: usize| -> Vec<Seen<4>> {
        let grain = |g: &kangal_particles::grains::Seen| Seen {
            id: g.id,
            at: g.at,
            turn: g.turn,
            shape: g.kind as usize,
            size: g.size,
            values: [
                g.velocity.length() / M,
                g.press,
                f64::from(g.mark + 1),
                if is_warm { g.temperature } else { f64::NAN },
            ],
        };
        ran.frames[k].grains.iter().map(grain).collect()
    };
    let ids: Vec<_> = bodies.iter().map(|b| b.id).collect();
    let pictures = drawn(
        scene,
        &ids,
        &shapes,
        &moments,
        &seen,
        [&GRAIN_SPEED, &GRAIN_FORCE, &GRAIN_GROUP, &GRAIN_WARMTH],
        &[mean, hardest, worn],
    );
    let mut notes = scene.notes.clone();
    notes.push(format!(
        "{} steps of {:.2} \u{b5}s",
        ran.steps,
        ran.step * 1e6
    ));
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
