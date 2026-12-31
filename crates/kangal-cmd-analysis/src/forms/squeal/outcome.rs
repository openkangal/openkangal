// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a squeal study tells: the friction at which a motion begins to grow, which
//! one it is, and pictures of it and of the pressure.

use crate::analysis::{FormCell, FormValues, ItemId, Values, Weight, SQUEAL};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{Computed, Job, Parts};
use glam::DVec3;
use kangal_analysis::structure::{AtFriction, SquealMotion, SquealResult};
use kangal_field::{larger, largest};
use std::sync::Arc;

const PERCENT: f64 = 100.0;

/// How fast it grows, in percent of the critical damping; below zero it dies out.
fn growth(m: &SquealMotion) -> f64 {
    -PERCENT * m.ratio()
}

/// The motion of `at` that grows most, or dies out most slowly.
fn first(at: &AtFriction) -> Option<&SquealMotion> {
    (at.motions.iter()).max_by(|a, b| growth(a).total_cmp(&growth(b)))
}

/// The pictures: the steady sliding, then the motions with a shape.
struct Pictures {
    rows: Vec<Vec<FormCell>>,
    steps: Vec<Step>,
}

/// Of the two moments of a swing the one that moves more, its longest way 1.
fn drawn([now, later]: &[Vec<DVec3>; 2]) -> Vec<DVec3> {
    let size = |v: &[DVec3]| largest(v.iter().map(|d| d.length()));
    let (a, b) = (size(now), size(later));
    let (own, most) = if a >= b { (now, a) } else { (later, b) };
    match most > 0.0 {
        true => own.iter().map(|d| *d / most).collect(),
        false => own.clone(),
    }
}

impl Pictures {
    fn of(at: &AtFriction) -> Pictures {
        let none = || FormCell::from("-".to_owned());
        let state = "steady sliding, pressure".to_owned();
        let mut out = Pictures {
            rows: vec![vec![state.into(), at.friction.into(), none(), none()]],
            steps: vec![Step {
                displacement: at.pressed.displacement.clone(),
                contact_pressure: at.pressed.pressure.clone(),
                ..Step::default()
            }],
        };
        for m in &at.motions {
            let Some(shape) = &m.shape else { continue };
            let name = match m.grows {
                true => "motion that grows",
                false => "motion nearest to it",
            };
            out.rows.push(vec![
                name.to_owned().into(),
                at.friction.into(),
                m.frequency.into(),
                growth(m).into(),
            ]);
            out.steps.push(Step {
                at: m.frequency,
                displacement: drawn(shape),
                ..Step::default()
            });
        }
        out
    }
}

fn frictions(all: &[AtFriction]) -> Vec<Vec<FormCell>> {
    let row = |at: &AtFriction| {
        let own = first(at);
        let or_none = |v: Option<f64>| v.map_or("-".to_owned().into(), FormCell::from);
        vec![
            at.friction.into(),
            (at.motions.iter().filter(|m| m.grows).count() as f64).into(),
            or_none(own.map(|m| m.frequency)),
            or_none(own.map(growth)),
        ]
    };
    all.iter().map(row).collect()
}

fn said(mut values: FormValues, r: &SquealResult, falls: bool) -> FormValues {
    let all = &r.at;
    let highest = all.last().map_or(0.0, |a| a.friction);
    values = match r.limit() {
        (Some(quiet), Some(limit)) => values.say(
            Weight::Critical,
            format!(
                "It squeals from a friction between {quiet:.3} and {limit:.3} on: steady sliding \
                 does not last."
            ),
        ),
        (None, Some(limit)) => values.say(
            Weight::Critical,
            format!("It squeals already at a friction of {limit:.3}, the smallest one looked at."),
        ),
        _ => values.say(
            Weight::Good,
            format!("No motion grows up to a friction of {highest:.3}."),
        ),
    };
    let again = all
        .iter()
        .skip_while(|a| !a.squeals())
        .any(|a| !a.squeals());
    if again {
        values = values.say(
            Weight::Note,
            "At a larger friction it is quiet again in places: look at the table.",
        );
    }
    if all.iter().any(|a| !a.complete) {
        values = values.say(
            Weight::Warning,
            "Not all motions up to the highest frequency were found: another one may grow. Ask \
             for more motions, or for a lower frequency.",
        );
    }
    if falls {
        values = values.say(
            Weight::Note,
            "Friction that falls with the speed feeds motions along the faces whatever its size.",
        );
    }
    values.say(
        Weight::Note,
        "How loud it is does not follow from this: a motion that grows does so until it is large.",
    )
}

pub(super) fn computed(job: &Job, r: SquealResult, bodies: &[ItemId]) -> Computed {
    let limit = r.limit();
    let heard = (r.at.iter().find(|a| a.squeals())).or(r.at.last());
    let mut values = FormValues::of(&SQUEAL).table("frictions", frictions(&r.at));
    if let Some(quiet) = limit.0 {
        values = values.number("quiet", quiet);
    }
    if let Some(first) = limit.1 {
        values = values.number("limit", first);
    }
    let line =
        r.at.iter()
            .filter_map(|a| Some([a.friction, growth(first(a)?)]));
    let line: Vec<[f64; 2]> = line.collect();
    if line.len() > 1 {
        let name = "Motion that grows most".to_owned();
        values = values.chart("growth", vec![(name, line)]);
    }
    let mut steps = Vec::new();
    if let Some(at) = heard {
        if let Some(m) = first(at).filter(|_| limit.1.is_some()) {
            values = values
                .number("frequency", m.frequency)
                .number("growth", growth(m));
        }
        let faces = at.pressed.faces.iter();
        let most = faces.clone().map(|f| f.3).fold(0.0, larger);
        let row = |(name, push, area, most): &(String, f64, f64, f64)| {
            vec![
                name.clone().into(),
                (*push).into(),
                (*area).into(),
                (*most).into(),
            ]
        };
        let pictures = Pictures::of(at);
        let shown = usize::from(pictures.steps.len() > 1);
        values = values
            .number("pressure", most)
            .table("faces", faces.map(row).collect())
            .table("pictures", pictures.rows)
            .first_shown(shown);
        steps = pictures.steps;
    }
    let falls = job.study.kind.form();
    let falls = falls.is_some_and(|f| f.settings.get("falls") > 0.0);
    let values = said(values, &r, falls);
    Computed {
        values: Values::Form(values),
        elements: r.shape.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(bodies, &r.shape.bodies),
            joints: Vec::new(),
            notes: r.notes,
        },
        fields: Fields {
            skin: Arc::new(Skin {
                nodes: r.shape.nodes,
                triangles: r.shape.skin,
                parabolic: job.parabolic(),
                faces: Vec::new(),
            }),
            steps,
        },
    }
}
