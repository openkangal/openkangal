// SPDX-License-Identifier: AGPL-3.0-or-later
//! Board Vibration study: what holds the board and how its frame shakes as
//! `kangal-boards` takes them, and the bow under each part as a table and
//! pictures.

use super::blown;
use super::body::{all_of, doubts, place, refused, why, Axes, BoardBody};
use super::picture::{at_corners, Drawn, On, Picture};
use crate::analysis::{
    FieldValues, FormCell, FormValues, Settings, Values, Weight, BOARD_BOW, BOARD_PART,
    BOARD_SHAKEN,
};
use crate::analysis_fields::{Fields, Step};
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use crate::forms::conditions::OnEach;
use crate::material::Material;
use glam::DVec3;
use kangal_analysis::{AnalysisError, Axes as Along, Hold, Stage, Watch};
use kangal_boards::plate::{self, Plate, Swings};
use kangal_boards::shaking::{shaken, Answer, Shake, Shaken, Style, TOO_FAR};
use kangal_boards::shock::struck;
use kangal_boards::{Grid, Rect};
use std::sync::Arc;

pub(super) struct ShakingEngine;

/// s in an hour.
const HOUR: f64 = 3600.0;
/// A direction square to the board to this part of it.
const SQUARE: f64 = 0.7;
/// Less of the mass than this in the motions looked for is told.
const ENOUGH: f64 = 0.6;

fn style(s: &Settings) -> Style {
    match s.chosen("joined") {
        "leadless" => Style::Leadless,
        "leads" => Style::Bent,
        "pins" => Style::Pins,
        "axial" => Style::Axial,
        _ => Style::Balls,
    }
}

/// How the frame moves: a sine, or a density that rises with the frequency,
/// stays, and falls with it again.
fn shake(s: &Settings) -> Result<Shake, AnalysisError> {
    let [from, to] = ["from", "to"].map(|id| s.get(id));
    if from >= to {
        return Err(why(
            "the shaking must end at a higher frequency than it begins",
        ));
    }
    if s.chosen("shaking") == "sine" {
        return Ok(Shake::Sine {
            size: s.get("size"),
            range: [from, to],
        });
    }
    let level = s.get("density");
    let rises = s.get("rises_to").clamp(from, to);
    let falls = s.get("falls_from").clamp(rises, to);
    // 3 dB for each doubling.
    let mut out = vec![[from, level * from / rises]];
    for f in [rises, falls] {
        if f > out[out.len() - 1][0] {
            out.push([f, level]);
        }
    }
    if to > falls {
        out.push([to, level * falls / to]);
    }
    Ok(Shake::Random(out))
}

/// Does `hold` keep a point from moving square to the board? With `true` when
/// it keeps it from tilting too.
fn holds(hold: &Hold, axes: &Axes) -> Option<bool> {
    let square = |d: DVec3| d.dot(axes.up).abs() > SQUARE;
    match hold {
        Hold::Clamp => Some(true),
        Hold::Directions {
            axes: along,
            values,
        } => {
            let own = match along {
                Along::Part => [DVec3::X, DVec3::Y, DVec3::Z],
                Along::Turned(all) => *all,
                // Round a hole through the board only the third is square to
                // it.
                Along::Around { direction, .. } => [DVec3::ZERO, DVec3::ZERO, *direction],
            };
            let held = own
                .iter()
                .zip(values)
                .any(|(d, v)| v.is_some() && square(*d));
            held.then_some(false)
        }
        _ => None,
    }
}

/// Points of the faces `faces`, no further apart than `step`, in the plane of
/// the board.
fn points(body: &BodyOf, axes: &Axes, faces: &[usize], step: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let own = body.solid.mesh.tris.iter();
    for t in own.filter(|t| faces.contains(&(t.face as usize))) {
        let [a, b, c] = t.p;
        let longest = (b - a).length().max((c - b).length()).max((a - c).length());
        let n = (longest / step).ceil().max(1.0) as usize;
        for i in 0..=n {
            for j in 0..=n - i {
                let [u, v] = [i, j].map(|k| k as f64 / n as f64);
                out.push(axes.flat(a + (b - a) * u + (c - a) * v));
            }
        }
    }
    out
}

/// What holds the board; `guide`: how stiffly the holds that let it tilt keep
/// it from doing so, N·mm for each radian and mm.
pub(super) fn held(
    job: &Job,
    bodies: &[BodyOf],
    body: &BoardBody,
    step: f64,
    guide: f64,
) -> Result<Vec<plate::Hold>, AnalysisError> {
    let all = OnEach::new(job, bodies).restraints()?;
    let own = all.into_iter().nth(body.number).unwrap_or_default();
    let mut out = Vec::new();
    // They stand in the order of the study.
    for (r, item) in own.iter().zip(&job.study.restraints) {
        if r.faces.is_empty() {
            continue;
        }
        let clamped = holds(&r.hold, &body.axes).ok_or_else(|| {
            why(format!(
                "{} lets the board move square to itself, so it holds nothing here",
                item.name
            ))
        })?;
        out.push(plate::Hold {
            places: points(&bodies[body.number], &body.axes, &r.faces, step),
            clamped,
            turning: if clamped { 0.0 } else { guide },
        });
    }
    Ok(out)
}

pub(super) fn plate_of(job: &Job, body: &BoardBody, grid: &Grid, m: &Material) -> Plate {
    Plate {
        grid: grid.clone(),
        thickness: body.thickness,
        young: m.young_modulus,
        poisson: m.poisson_ratio,
        mass: body.thickness * m.density_per_mm3(),
        loads: all_of(job, &BOARD_PART)
            .map(|(_, s)| (place(&s), s.get("mass")))
            .collect(),
    }
}

pub(super) fn text(s: &str) -> FormCell {
    s.to_owned().into()
}

/// The part that fails first, with what it bears.
fn first<'a>(names: &[&'a str], r: &Answer) -> Option<(&'a str, Shaken)> {
    let all = names.iter().copied().zip(r.parts.iter().copied());
    all.min_by(|a, b| a.1.life.total_cmp(&b.1.life))
}

/// The motions of the board and how far it swings by the heights of its cells.
pub(super) fn of_motions(swings: &Swings, heights: &[f64]) -> FormValues {
    let motion = |(k, f): (usize, &f64)| {
        let share = 1e3 * swings.forces[k].powi(2) / swings.mass;
        vec![(k as f64 + 1.0).into(), (*f).into(), share.into()]
    };
    FormValues::of(&BOARD_SHAKEN)
        .number("lowest", swings.frequencies[0])
        .number("bow", kangal_field::largest(heights.iter().copied()))
        .number("mass", swings.mass)
        .table(
            "motions",
            swings.frequencies.iter().enumerate().map(motion).collect(),
        )
}

/// `out` with a word when the motions are too few.
fn carried(out: FormValues, swings: &Swings) -> FormValues {
    if swings.moved() >= ENOUGH {
        return out;
    }
    let text = format!(
        "The motions looked for carry {:.0} % of the mass: ask for more of them.",
        100.0 * swings.moved()
    );
    out.say(Weight::Warning, text)
}

fn values(s: &Settings, names: &[&str], swings: &Swings, r: &Answer) -> FormValues {
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by(|a, b| r.parts[*a].life.total_cmp(&r.parts[*b].life));
    let row = |i: usize| {
        let p = &r.parts[i];
        vec![
            text(names[i]),
            p.bow.into(),
            p.limit.into(),
            (p.bow / p.limit).into(),
            p.frequency.into(),
            match p.life.is_finite() {
                true => (p.life / HOUR).into(),
                false => text("-"),
            },
        ]
    };
    let used = r
        .parts
        .iter()
        .map(|p| p.bow / p.limit)
        .fold(0.0, kangal_field::larger);
    let mut out = of_motions(swings, &r.heights)
        .number("used", used)
        .table("shaken", order.into_iter().map(row).collect());
    if let Some((name, p)) = first(names, r) {
        let (hours, wanted) = (p.life / HOUR, s.get("hours"));
        out = out.number("hours", hours);
        out = if p.bow > TOO_FAR * p.limit {
            let text = format!(
                "The board bows {:.1} times as far under {name} as its joints bear: they break \
                 within a few swings.",
                p.bow / p.limit
            );
            out.say(Weight::Critical, text)
        } else if hours < wanted {
            let text = format!(
                "The joints of {name} fail first, after about {hours:.2} hours of this shaking; \
                 {wanted} are wanted."
            );
            out.say(Weight::Critical, text)
        } else if wanted <= 0.0 {
            let text = format!(
                "The joints of {name} fail first, after about {hours:.2} hours of this shaking. \
                 Type the hours wanted to have that judged."
            );
            out.say(Weight::Note, text)
        } else {
            let text = format!(
                "All joints bear {wanted} hours of this shaking; those of {name} are the first \
                 to fail."
            );
            out.say(Weight::Good, text)
        };
    }
    out
}

/// Motion `k` as displacements, its largest 1.
fn shape(picture: &Picture, swings: &Swings, k: usize, axes: &Axes, under: &[f64]) -> Vec<DVec3> {
    let corners = swings.corners(k);
    let at = |on: &On| match *on {
        On::Board(_, c) => corners[c].unwrap_or(0.0),
        On::Part(p) => under[p],
    };
    let all: Vec<f64> = picture.on.iter().map(at).collect();
    let largest = all
        .iter()
        .map(|v| v.abs())
        .fold(f64::MIN_POSITIVE, f64::max);
    all.iter().map(|v| axes.up * (v / largest)).collect()
}

/// The mean of the cells of each part.
pub(super) fn under(grid: &Grid, parts: &[Rect], cells: &[f64]) -> Vec<f64> {
    let mean = |r: &Rect| {
        let own = grid.under(r);
        own.iter().map(|n| cells[*n]).sum::<f64>() / own.len().max(1) as f64
    };
    parts.iter().map(mean).collect()
}

impl OnBodies for ShakingEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let own = job.study.kind.form();
        let own = own.filter(|f| f.of.id == BOARD_SHAKEN.id);
        let s = own
            .ok_or(AnalysisError::BadInput("the settings of the shaking"))?
            .settings;
        let is_blow = s.chosen("shaking") == "shock";
        // What cannot be is refused before anything is computed.
        let shake = (!is_blow).then(|| shake(&s)).transpose()?;
        if !(watch.stage)(Stage::Mesh) {
            return Err(AnalysisError::Stopped);
        }
        let body = BoardBody::of(job, bodies)?;
        let grid = body.grid(job, bodies)?;
        let material = bodies[body.number].material.as_deref();
        let material = material.ok_or(AnalysisError::BadInput("the material"))?;
        let holds = held(
            job,
            bodies,
            &body,
            grid.step[0].min(grid.step[1]),
            s.get("guide"),
        )?;
        let mut names = Vec::new();
        let mut parts = Vec::new();
        let mut drawn = Vec::new();
        for (name, own) in all_of(job, &BOARD_PART) {
            let place = place(&own);
            if grid.under(&place).is_empty() {
                return Err(why(format!("{name} does not stand on the board")));
            }
            names.push(name);
            parts.push((place, style(&own)));
            drawn.push(Drawn {
                place,
                side: own.count("side"),
                height: own.get("height"),
            });
        }
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let plate = plate_of(job, &body, &grid, material);
        let swings = plate.swings(&holds, s.count("modes"), &watch.stopped);
        let swings = swings.map_err(refused)?;
        let (outline, damping) = (&body.outline, s.get("damping"));
        let (mut values, reached) = match &shake {
            Some(shake) => {
                let r = shaken(
                    &swings,
                    outline,
                    body.thickness,
                    &parts,
                    shake,
                    damping,
                    &watch.stopped,
                );
                let r = r.map_err(refused)?;
                (values(&s, &names, &swings, &r), r.heights)
            }
            None => {
                let r = struck(
                    &swings,
                    outline,
                    body.thickness,
                    &parts,
                    &blown::blow(&s),
                    damping,
                    &watch.stopped,
                );
                let r = r.map_err(refused)?;
                (blown::values(&names, &swings, &r), r.heights)
            }
        };
        values = carried(values, &swings);
        for doubt in doubts(job, &grid) {
            values = values.say(Weight::Warning, doubt);
        }
        let picture = Picture::of(&body, &grid, &drawn);
        let corners = at_corners(&grid, &reached);
        let places: Vec<Rect> = parts.iter().map(|p| p.0).collect();
        let of_parts = under(&grid, &places, &reached);
        let bow = |on: &On| match *on {
            On::Board(_, c) => corners[c],
            On::Part(p) => of_parts[p],
        };
        let bows: Vec<f64> = picture.on.iter().map(bow).collect();
        let step = |(k, f): (usize, &f64)| {
            let under = under(&grid, &places, &swings.heights(k));
            Step {
                at: *f,
                displacement: shape(&picture, &swings, k, &body.axes, &under),
                forms: vec![FieldValues::plain(&BOARD_BOW, bows.clone())],
                ..Step::default()
            }
        };
        let steps = swings.frequencies.iter().enumerate().map(step).collect();
        Ok(Computed {
            values: Values::Form(values),
            elements: grid.cells().count(),
            meshes: Vec::new(),
            parts: Parts {
                bodies: picture.solved(bodies[body.number].id),
                ..Parts::default()
            },
            fields: Fields {
                skin: Arc::new(picture.skin),
                steps,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn a_density_rises_stays_and_falls() {
        let usual = Filled::usual(&BOARD_SHAKEN);
        let points = |f: &Filled<_>| match shake(&f.settings).unwrap() {
            Shake::Random(p) => p,
            Shake::Sine { .. } => panic!("a sine"),
        };
        let p = points(&usual);
        assert_eq!(p.len(), 4);
        assert!((p[0][1] - 0.01).abs() < 1e-12 && p[1] == [80.0, 0.04]);
        assert!((p[3][1] - 0.04 * 350.0 / 2000.0).abs() < 1e-12);
        // The same everywhere.
        let flat = [("rises_to", 1.0), ("falls_from", 1e5)];
        let flat = flat
            .iter()
            .fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        assert_eq!(points(&flat), [[20.0, 0.04], [2000.0, 0.04]]);
        let none = usual.with("to", 10.0).unwrap();
        assert!(shake(&none.settings).is_err());
    }

    #[test]
    fn only_what_holds_square_to_the_board_counts() {
        let axes = Axes::of(DVec3::Z);
        let along = |values| Hold::Directions {
            axes: Along::Part,
            values,
        };
        assert_eq!(holds(&Hold::Clamp, &axes), Some(true));
        assert_eq!(holds(&along([None, None, Some(0.0)]), &axes), Some(false));
        assert_eq!(holds(&along([Some(0.0), Some(0.0), None]), &axes), None);
        assert_eq!(holds(&Hold::Slide, &axes), None);
    }
}
