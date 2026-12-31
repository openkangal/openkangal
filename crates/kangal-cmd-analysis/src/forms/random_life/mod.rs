// SPDX-License-Identifier: AGPL-3.0-or-later
//! Random Fatigue study (docs/design/fatigue.md, "Random vibration"): the life
//! under the stresses a Random Vibration study found, one at a steady frequency
//! or a run through a range of them (`swung.rs`), or both.

mod swung;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{
    FieldForm, FieldId, FieldValues, FormValues, Values, Weight, RANDOM_HOURS, RANDOM_LIFE,
    RANDOM_MIDDLE, RANDOM_PACE, RANDOM_REGULAR, RANDOM_STRESS, RANDOM_USED, SWUNG_STRESS,
};
use crate::analysis_fields::{Fields, Step};
use crate::engines::fatigue::{failed, pieces};
use crate::engines::{Computed, Fed, Job, Outcome, Parts};
use crate::progress;
use kangal_analysis::fatigue::{
    random_damage, Count, RandomCycles, RandomStress, Sine, Strength, StressLife,
};
use kangal_analysis::AnalysisError;
use std::borrow::Cow;
use swung::Swung;

/// Longer lives are shown as this, h.
const LONGEST: f64 = 1e12;
/// Shares above this are shown as this.
const MOST_USED: f64 = 1e6;

fn compute(job: &Job) -> Outcome {
    const GONE: AnalysisError = AnalysisError::BadInput("the random stresses of the other case");
    let asked = job.study.kind.form().ok_or(GONE)?.settings;
    let find = |what: &str| job.fed.iter().find(|f| f.input.what == what);
    let (random, swung) = (find(RANDOM_STRESS), find(SWUNG_STRESS));
    let fed: &Fed = random.or(swung).ok_or(GONE)?;
    let swung = swung.map(|s| Swung::of(job, s, fed)).transpose()?;
    if random.is_some() && swung.as_ref().is_some_and(Swung::runs) {
        return Err(AnalysisError::Condition(
            "a run through the frequencies in a random vibration is not worked out: take one of \
             them out, or let the harmonic response stay at its frequency"
                .into(),
        ));
    }
    let step = fed.fields.steps.first().ok_or(GONE)?;
    let nodes = fed.fields.skin.nodes.len();
    let kept = |form: &'static FieldForm| {
        let own = step.form(FieldId(form)).filter(|f| f.sizes.len() == nodes);
        own.map(|f| f.sizes.as_slice()).ok_or_else(|| {
            AnalysisError::Condition(
                "the random vibration was computed before it kept how often its stresses come: \
                 compute it again"
                    .into(),
            )
        })
    };
    let count = match asked.chosen("band") {
        "wide" => Count::Lowered,
        "narrow" => Count::Narrow,
        _ => Count::Dirlik,
    };
    // With a sine the random part counts as a narrow band.
    let spread = random.is_some() && swung.is_none() && count == Count::Dirlik;
    let none = || Cow::Owned(vec![0.0; nodes]);
    let (pace, regular, rms) = match random {
        Some(_) => {
            let rms = Some(step.von_mises.as_slice()).filter(|s| s.len() == nodes);
            let kept = |form| kept(form).map(Cow::Borrowed);
            let rms = Cow::Borrowed(rms.ok_or(GONE)?);
            (kept(&RANDOM_PACE)?, kept(&RANDOM_REGULAR)?, rms)
        }
        None => (none(), none(), none()),
    };
    let middle: &[f64] = match spread {
        true => kept(&RANDOM_MIDDLE)?,
        false => &[],
    };
    let cycles = RandomCycles {
        count,
        highest: asked.get("highest"),
    };
    let peak = |n: usize| {
        let sine = swung.as_ref().map_or(0.0, |s| s.size[n]);
        cycles.highest * rms[n] + sine
    };
    let wanted = asked.get("hours");
    let kelvin = job.stands_at();
    let mut hours = vec![LONGEST; nodes];
    let mut used = vec![0.0; nodes];
    let mut ends = false;
    // The place that breaks first, or where nothing does the one with the
    // highest peak, its body and the largest stress it stands.
    let mut worst: Option<(usize, String, Option<f64>)> = None;
    for piece in pieces(job, fed)? {
        let on = piece.nodes.clone();
        let data = piece.material.full_data();
        let refused = |e| failed(&piece.name, e);
        let own = StressLife::of(&data, kelvin).map_err(refused)?;
        let tensile = own.tensile;
        ends |= own.curve.limit;
        let stress = RandomStress {
            rms: rms.get(on.clone()).ok_or(GONE)?,
            pace: &pace[on.clone()],
            regular: &regular[on.clone()],
            middle: middle.get(on.clone()).unwrap_or_default(),
            sine: (swung.as_ref()).map(|s| Sine {
                size: &s.size[on.clone()],
                frequency: s.frequency,
            }),
        };
        let strength = Strength::Stress(own);
        let going = &mut |_| !progress::cancelled();
        let each_hour: Vec<f64> = match swung.as_ref().filter(|s| s.runs()) {
            Some(s) => s.each_hour(on.clone(), &strength, going).map_err(refused)?,
            None => random_damage(&stress, &strength, cycles, going)
                .map_err(refused)?
                .into_iter()
                .map(|d| 3600.0 * d.each_second)
                .collect(),
        };
        for (n, an_hour) in on.zip(each_hour) {
            hours[n] = if an_hour > 0.0 {
                (1.0 / an_hour).min(LONGEST)
            } else {
                LONGEST
            };
            used[n] = (an_hour * wanted).min(MOST_USED);
            let rank = |n: usize| (hours[n], -peak(n));
            let more = worst.as_ref().is_none_or(|w| rank(n) < rank(w.0));
            if more {
                worst = Some((n, piece.name.clone(), tensile));
            }
        }
    }
    let (at, name, tensile) = worst.ok_or(GONE)?;
    let place = fed.fields.skin.nodes[at]
        .to_array()
        .map(|v| format!("{v:.1}"))
        .join(", ");
    let mut values = FormValues::of(&RANDOM_LIFE)
        .number("used", used[at])
        .number("rms", rms[at])
        .number(
            "pace",
            match &swung {
                Some(s) if random.is_none() => s.frequency,
                _ => pace[at],
            },
        );
    if let Some(s) = &swung {
        values = values.number("sine", s.size[at]);
    }
    values = match hours[at] < LONGEST {
        true => values.number("hours", hours[at]).say(
            if used[at] < 1.0 {
                Weight::Good
            } else {
                Weight::Warning
            },
            format!(
                "{name} breaks first at {place} mm, after {:.3} h; {:.3} h are wanted.",
                hours[at], wanted
            ),
        ),
        false => values.say(Weight::Good, "No cycle does damage by the S-N curve."),
    };
    let peak = peak(at);
    if tensile.is_some_and(|t| peak > t) {
        values = values.say(
            Weight::Warning,
            format!(
                "The highest peak counted there, {peak:.0} MPa, is above the tensile strength: it \
                 can break at once."
            ),
        );
    }
    values = values
        .say(
            Weight::Note,
            "Cycles about zero: a stress that is there all the time shortens the life and is not \
             counted.",
        )
        .say(
            Weight::Note,
            match ends {
                true => {
                    "The S-N curve counts as the material has it: nothing is taken off for a \
                     rough surface, for size or for reliability, and cycles below its endurance \
                     limit do no damage, though larger ones may have started a crack."
                }
                false => {
                    "The S-N curve counts as the material has it: nothing is taken off for a \
                     rough surface, for size or for reliability."
                }
            },
        )
        .say(
            Weight::Note,
            match (&swung, count) {
                (Some(s), _) => s.said(random.is_some()),
                (None, Count::Lowered) => {
                    "Cycles after Rayleigh, with the factor of Wirsching and Light for a wide \
                     band; damage added after Miner."
                }
                (None, Count::Narrow) => {
                    "Cycles after Rayleigh, as of a narrow band everywhere: on the safe side for a \
                     wide one; damage added after Miner."
                }
                (None, Count::Dirlik) => {
                    "Cycles after Dirlik, and where the band falls into parts far from each other \
                     not less damage than after Wirsching and Light; damage added after Miner."
                }
            },
        );
    let names = job.fed.iter().filter_map(|f| job.a.study(f.input.from));
    let from: Vec<&str> = names.map(|s| s.name.as_str()).collect();
    let from = from.join(" and ");
    Ok(Computed {
        values: Values::Form(values),
        elements: fed.solution.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: fed.solution.bodies.clone(),
            joints: Vec::new(),
            notes: vec![format!("from the stresses of {from}")],
        },
        fields: Fields {
            skin: fed.fields.skin.clone(),
            steps: vec![Step {
                forms: vec![
                    FieldValues::plain(&RANDOM_USED, used),
                    FieldValues::plain(&RANDOM_HOURS, hours),
                    FieldValues::plain(&RANDOM_PACE, pace.into_owned()),
                    FieldValues::plain(&RANDOM_REGULAR, regular.into_owned()),
                ],
                ..Step::default()
            }],
        },
    })
}
