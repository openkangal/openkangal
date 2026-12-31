// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stream past the blades of a Wheel Response study: what the user says
//! of it, and what is told of the damping it makes
//! (docs/design/blades-in-the-stream.md).

use crate::analysis::WHEEL_RESPONSE;
use crate::analysis::{FormCell, FormValues, Item, Line, Load, Settings, Study, Weight};
use crate::analysis_case::per_second;
use crate::engines::Job;
use crate::forms::sector::SectorCase;
use kangal_analysis::structure::wheel_response::{
    BladeStream, OwnWave, ResponsePlan, StreamTold, Wakes, WaveDamping, WheelAnswer,
};
use kangal_analysis::AnalysisError;
use std::f64::consts::TAU;

/// t/mm³ in 1 kg/m³.
const DENSITY: f64 = 1e-12;
/// Beyond this part of the speed of sound the numbers of thin plates in an
/// even stream are off.
const SLOW: f64 = 0.3;

/// The loads of the study that are filled in as number `form` of its forms.
fn of_form(study: &Study, form: usize) -> impl Iterator<Item = (&Item<Load>, Settings)> {
    let id = WHEEL_RESPONSE.loads[form].id;
    study.loads.iter().filter_map(move |l| match &l.what {
        Load::Form(f) if f.of.id == id => Some((l, f.settings)),
        _ => None,
    })
}

/// The stream of the study `s`, when it has one.
pub(super) fn stream(
    job: &Job,
    s: &Settings,
    case: &SectorCase,
) -> Result<Option<BladeStream>, AnalysisError> {
    let mut all = of_form(job.study, 3);
    let Some((item, own)) = all.next() else {
        return Ok(None);
    };
    if let Some((other, _)) = all.next() {
        return Err(AnalysisError::Condition(format!(
            "{} and {}: one stream passes the blades; pick all faces of the blade in one",
            item.name, other.name
        )));
    }
    let along = own.get("along");
    if along == 0.0 {
        return Ok(None);
    }
    Ok(Some(BladeStream {
        faces: case.faces(job, item),
        along,
        full: per_second(s.get("fastest")),
        turned: own.get("turned"),
        density: own.get("density") * DENSITY,
        sound: own.get("sound"),
        strips: own.count("strips"),
        wakes: (own.count("vanes") > 0).then(|| Wakes {
            count: own.count("vanes"),
            deep: 0.01 * own.get("deep"),
            wide: own.get("wide"),
            harmonics: own.count("harmonics"),
        }),
    }))
}

/// The waves whose damping is typed.
pub(super) fn by_wave(study: &Study, s: &Settings) -> Result<Vec<WaveDamping>, AnalysisError> {
    let most = s.count("sectors") / 2;
    let mut out = Vec::new();
    for (item, _) in of_form(study, 4) {
        if item.rows.is_empty() {
            let why = format!("{} has no table of waves yet", item.name);
            return Err(AnalysisError::Condition(why));
        }
        for r in &item.rows {
            let diameters = r[0] as usize;
            if diameters > most {
                return Err(AnalysisError::Condition(format!(
                    "{}: {diameters} waves do not fit around the wheel; it has {most} at most, half \
                     its sectors",
                    item.name
                )));
            }
            out.push(WaveDamping {
                diameters,
                runs: r[1] as i8,
                damping: 0.01 * r[2],
            });
        }
    }
    Ok(out)
}

fn mean(all: &[&OwnWave]) -> f64 {
    all.iter().map(|w| w.damping).sum::<f64>() / all.len() as f64
}

fn least<'a>(all: impl IntoIterator<Item = &'a OwnWave>) -> Option<&'a OwnWave> {
    all.into_iter()
        .min_by(|a, b| a.damping.total_cmp(&b.damping))
}

/// Those with the same number among the motions of their waves.
fn by_number(all: &[OwnWave]) -> Vec<Vec<&OwnWave>> {
    let most = all.iter().map(|w| w.number).max().unwrap_or(0);
    (1..=most)
        .map(|n| all.iter().filter(|w| w.number == n).collect())
        .collect()
}

/// From a blade to the next against the turning, degrees.
fn step(w: &OwnWave, sectors: usize) -> f64 {
    let way = if w.runs < 0 { -1.0 } else { 1.0 };
    way * 360.0 * w.diameters as f64 / sectors as f64
}

/// The damping of the waves as a table, a chart and a number.
pub(super) fn told(out: FormValues, plan: &ResponsePlan, answer: &WheelAnswer) -> FormValues {
    let Some(least_of_all) = least(answer.own.iter().flatten()) else {
        return out;
    };
    let mut rows: Vec<Vec<FormCell>> = Vec::new();
    for (speed, all) in plan.speeds.iter().zip(&answer.own) {
        for (i, own) in by_number(all).into_iter().enumerate() {
            let Some(w) = least(own.iter().copied()) else {
                continue;
            };
            rows.push(vec![
                FormCell::from(60.0 * speed / TAU),
                FormCell::from((i + 1) as f64),
                FormCell::from(w.diameters as f64),
                FormCell::from(super::outcome::way(w.runs).to_owned()),
                FormCell::from(w.frequency),
                FormCell::from(100.0 * w.damping),
                FormCell::from(100.0 * mean(&own)),
            ]);
        }
    }
    let last = answer.own.last().map_or(&[][..], Vec::as_slice);
    let line = |(i, own): (usize, Vec<&OwnWave>)| -> Line {
        let at = |w: &&OwnWave| [step(w, plan.wheel.sectors), 100.0 * w.damping];
        let mut points: Vec<[f64; 2]> = own.iter().map(at).collect();
        points.sort_by(|a, b| a[0].total_cmp(&b[0]));
        (format!("motion {}", i + 1), points)
    };
    let lines = by_number(last).into_iter().enumerate().map(line).collect();
    out.number("least_damping", 100.0 * least_of_all.damping)
        .table("damped", rows)
        .chart("damping", lines)
}

/// What stands in words beside the numbers.
pub(super) fn said(plan: &ResponsePlan, answer: &WheelAnswer) -> Vec<(Weight, String)> {
    let mut out = Vec::new();
    let speeds = plan.speeds.iter().zip(&answer.own);
    let fed = speeds
        .filter_map(|(s, all)| least(all).map(|w| (s, w)))
        .min_by(|a, b| a.1.damping.total_cmp(&b.1.damping))
        .filter(|(_, w)| w.damping <= 0.0);
    if let Some((speed, w)) = fed {
        let what = match plan.stream {
            Some(_) => "the stream feeds",
            None => "by the damping typed for it something feeds",
        };
        out.push((
            Weight::Critical,
            format!(
                "At {:.0} 1/min {what} the wave of {} around the wheel, {}, at {:.0} Hz: its \
                 damping is {:.2} %, and its swing grows by itself (flutter).",
                60.0 * speed / TAU,
                w.diameters,
                super::outcome::way(w.runs),
                w.frequency,
                100.0 * w.damping
            ),
        ));
    }
    if answer.fed > 0 {
        out.push((
            Weight::Warning,
            format!(
                "{} resonances lie where a wave grows by itself: no peak is given for them.",
                answer.fed
            ),
        ));
    }
    if plan.stream.is_none() {
        if plan.by_wave.is_empty() {
            out.push((
                Weight::Note,
                "The damping by a stream past the part is not computed: it may be larger than the \
                 typed one, or negative. Blade Stream estimates it for thin blades."
                    .to_owned(),
            ));
        }
        return out;
    }
    out.push((
        Weight::Note,
        "The damping by the stream is an estimate for thin blades with little load on which the \
         stream stays: no gaps, no bend of the blade, no friction. It does not show that a wheel \
         is free of flutter."
            .to_owned(),
    ));
    if let Some(t) = &answer.stream {
        out.extend(of_stream(t, plan.wheel.sectors));
    }
    if answer.too_quick {
        out.push((
            Weight::Note,
            "Some strips swing too fast for their stream (over 10 by the half chord): it does \
             nothing there."
                .to_owned(),
        ));
    }
    out
}

fn of_stream(t: &StreamTold, sectors: usize) -> Vec<(Weight, String)> {
    let [hub, tip] = t.quickness;
    let mut out = vec![(
        Weight::Note,
        format!(
            "At the fastest speed the tip has a stream of {:.0} m/s, which meets the chord at {:.1} \
             degrees at most. The slowest motion swings with w b / W = {hub:.2} at the hub and \
             {tip:.2} at the tip, b the half chord.",
            1e-3 * t.fastest,
            t.met.to_degrees()
        ),
    )];
    if t.of_sound > SLOW {
        let mut text = format!(
            "The stream at the tip has {:.2} of the speed of sound; the estimate is made for less \
             than {SLOW}. Trust how the damping goes from wave to wave, not its size.",
            t.of_sound
        );
        if let Some([low, high]) = t.rings {
            let per = sectors as f64 / TAU;
            text += &format!(
                " Close to {:.1} waves against the turning and {:.1} with it the row rings, and \
                 not even that holds.",
                -low * per,
                high * per
            );
        }
        out.push((Weight::Warning, text));
    }
    out
}
