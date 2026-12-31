// SPDX-License-Identifier: AGPL-3.0-or-later
//! Judged Sound study (docs/design/heard-sound.md): a sound from a table or
//! made from another study, judged by `kangal_sound::heard`, and written as a
//! file every player reads.

mod file;
mod help;
mod made;
mod more;
mod recorded;
mod window;

pub(super) use window::register;
pub(in crate::forms) use window::WINDOW;

use super::asked;
use crate::analysis::{FormCell, FormValues, Line, Settings, Values, Weight, JUDGED_SOUND};
use crate::analysis_fields::Fields;
use crate::engines::{Computed, Job, Outcome, Parts};
use crate::progress;
use kangal_analysis::sound::sound_error;
use kangal_analysis::AnalysisError;
use kangal_sound::heard::{judge, phon, Field, Judged, Signal, BANDS, MIDDLES};
use kangal_sound::levels::together;

/// Points of a chart: the study keeps them in its document.
const POINTS: usize = 400;
/// The first third and the middle of each octave.
const OCTAVES: [(usize, &str); 8] = [
    (3, "63 Hz"),
    (6, "125 Hz"),
    (9, "250 Hz"),
    (12, "500 Hz"),
    (15, "1 kHz"),
    (18, "2 kHz"),
    (21, "4 kHz"),
    (24, "8 kHz"),
];

fn refused(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

fn judged(job: &Job) -> Outcome {
    let s = asked(job.study, &JUDGED_SOUND)?;
    let from = job.fed.first();
    let from = from.and_then(|f| Some((job.a.study(f.input.from)?, &f.solution.values)));
    let taken = made::taken(job.study, &s)?;
    let sound = made::sound(job.study, &s, taken.as_ref(), from)?;
    let field = match s.chosen("field") {
        "free" => Field::Free,
        _ => Field::Diffuse,
    };
    let own = judge(&sound, field, &progress::cancelled).map_err(sound_error)?;
    let mut values = values(&sound, &own, &s);
    if let Some(taken) = &taken {
        let orders = taken.orders(&sound, &progress::cancelled)?;
        values = more::of_recording(values, taken, orders.as_ref(), taken.power()?.as_ref());
    }
    Ok(Computed {
        values: Values::Form(values),
        fields: Fields::default(),
        elements: 0,
        meshes: Vec::new(),
        parts: Parts::default(),
    })
}

/// The highest of each piece, so that short peaks are seen.
fn peaks(points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let most = |own: &[[f64; 2]]| own.iter().copied().max_by(|a, b| a[1].total_cmp(&b[1]));
    let size = points.len().div_ceil(POINTS).max(1);
    points.chunks(size).filter_map(most).collect()
}

/// The levels over the time: the whole as heard, and in octaves.
fn over_time(own: &Judged) -> Vec<Line> {
    let mut out = vec![("all, dB(A)".to_owned(), peaks(own.fast.clone()))];
    for (first, name) in OCTAVES {
        let of = |(i, l): (usize, &[f64; BANDS])| {
            let level = together(l[first..first + 3].iter().copied());
            [i as f64 * own.course.step, level]
        };
        let points: Vec<[f64; 2]> = own.course.levels.iter().enumerate().map(of).collect();
        // A silent band only makes the chart high.
        if points.iter().any(|p| p[1] > 0.0) {
            let shown = points.into_iter().map(|[t, l]| [t, l.max(0.0)]);
            out.push((name.to_owned(), peaks(shown.collect())));
        }
    }
    out
}

fn values(sound: &Signal, own: &Judged, s: &Settings) -> FormValues {
    let course = &own.course;
    let tone = |t: &kangal_sound::heard::HeardTone| {
        vec![
            FormCell::from(t.frequency),
            FormCell::from(t.level),
            FormCell::from(t.over_noise),
            FormCell::from(t.prominence),
            FormCell::from(if t.is_prominent { "yes" } else { "no" }.to_owned()),
        ]
    };
    let band = |(i, middle): (usize, &f64)| {
        let all = || course.levels.iter().map(move |l| l[i]);
        let mean = together(all()) - 10.0 * (course.levels.len() as f64).log10();
        let most = all().fold(f64::NEG_INFINITY, f64::max);
        [*middle, mean, most].map(FormCell::from).to_vec()
    };
    let bark = course.mean_specific();
    let place = |(i, n): (usize, &f64)| [0.1 * (i + 1) as f64, *n];
    let specific = bark.iter().enumerate().map(place).collect();
    let prominent = own.tones.iter().filter(|t| t.is_prominent).count();
    let loudness = course.n5();
    let mut out = FormValues::of(&JUDGED_SOUND)
        .number("loudness", loudness)
        .number("phon", course.phon5())
        .number("loudest", course.largest())
        .number("sharpness", course.mean_sharpness())
        .number("roughness", own.roughness.mean)
        .number("roughness_passed", own.roughness.passed)
        .number("fluctuation", own.unevenness.fluctuation)
        .number("level", own.level)
        .number("level_a", own.level_a)
        .number("bother", own.bother())
        .number("level_b", own.level_b)
        .number("level_c", own.level_c)
        .number("fast_max", own.fast_max)
        .number("slow_max", own.slow_max)
        .number("passed_10", own.passed[0])
        .number("passed_50", own.passed[1])
        .number("passed_90", own.passed[2])
        .number("event", own.event)
        .number("peak_c", own.peak_c)
        .number("prominent", prominent as f64)
        .table("tones", own.tones.iter().map(tone).collect())
        .table("bands", MIDDLES.iter().enumerate().map(band).collect())
        .chart(
            "loudness",
            vec![("loudness".to_owned(), peaks(course.points().collect()))],
        )
        .chart("levels", over_time(own))
        .chart("specific", vec![("mean".to_owned(), specific)])
        .chart("spectrum", more::spectrum(&own.spectrum, s))
        .chart(
            "roughness",
            vec![("roughness".to_owned(), peaks(own.roughness.course.clone()))],
        );
    out = more::day(out, own.level_a, s);
    if own.unevenness.beats > 0.0 {
        out = out.number("beats", own.unevenness.beats);
    }
    out = out.say(
        Weight::Note,
        format!(
            "It is felt {:.1} times as loud as a tone of 1 kHz with 40 dB, and as loud as one \
             with {:.0} dB.",
            loudness,
            phon(loudness)
        ),
    );
    if let Some(t) = own.tones.iter().find(|t| t.is_prominent) {
        let text = format!(
            "A tone at {:.0} Hz stands out of the rest; such a sound annoys more than its level \
             says.",
            t.frequency
        );
        out = out.say(Weight::Warning, text);
    }
    // The highest band ends at 14.1 kHz.
    if sound.rate < 28_200.0 {
        let text = format!(
            "The sound has {:.0} values a second: what is above {:.0} Hz cannot be in it.",
            sound.rate,
            0.5 * sound.rate
        );
        out = out.say(Weight::Warning, text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;
    use kangal_sound::heard::{steady, Tone};

    #[test]
    fn a_tone_gives_what_the_form_names() {
        let peak = 0.02 * std::f64::consts::SQRT_2;
        let tone = Tone {
            frequency: 1000.0,
            peak,
        };
        let sound = steady(&[tone], 1.0).unwrap();
        let own = judge(&sound, Field::Free, &|| false).unwrap();
        let v = values(&sound, &own, &Filled::usual(&JUDGED_SOUND).settings);
        assert!(v.fits(&JUDGED_SOUND), "{:?}", v.numbers);
        // 60 dB: 4 sone.
        assert!((v.numbers["loudness"][0] - 4.0).abs() < 0.25);
        assert_eq!(v.numbers["prominent"], [1.0]);
        assert_eq!(v.tables["bands"].len(), BANDS);
        assert!(v.charts.values().flatten().all(|l| l.1.len() <= POINTS));
        assert_eq!(v.said.len(), 2, "{:?}", v.said);
    }
}
