// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sound a Judged Sound study is about: its table, or made from what
//! another study found (docs/design/heard-sound.md, "Sounds from results").

use super::super::{asked, flowing};
use super::recorded::Taken;
use super::refused;
use crate::analysis::{Settings, Study, Values, FLOW_NOISE, JUDGED_SOUND};
use kangal_analysis::sound::sound_error;
use kangal_analysis::AnalysisError;
use kangal_sound::heard::{noise, run_up, steady, Signal, Tone};
use kangal_sound::levels::{a_weighting, IN_AIR, IN_LIQUID};
use std::f64::consts::SQRT_2;

/// `from`: the study that goes in, with what it found.
pub(super) fn made(
    study: &Study,
    from: Option<(&Study, &Values)>,
) -> Result<Signal, AnalysisError> {
    let s = asked(study, &JUDGED_SOUND)?;
    sound(study, &s, taken(study, &s)?.as_ref(), from)
}

/// The recording it is about, if it is about one.
pub(super) fn taken<'a>(
    study: &'a Study,
    s: &'a Settings,
) -> Result<Option<Taken<'a>>, AnalysisError> {
    match s.chosen("source") {
        "recording" => Taken::of(study, s).map(Some),
        _ => Ok(None),
    }
}

/// The same, with what was read of its recording.
pub(super) fn sound(
    study: &Study,
    s: &Settings,
    taken: Option<&Taken>,
    from: Option<(&Study, &Values)>,
) -> Result<Signal, AnalysisError> {
    if let Some(taken) = taken {
        return taken.sound();
    }
    if s.chosen("source") == "table" {
        let own = Signal::of_table(&study.curve).map_err(sound_error)?;
        return Ok(own.around_zero());
    }
    let none = || refused("choose the study whose sound is judged, or give a table");
    let (from, values) = from.ok_or_else(none)?;
    let length = s.get("length");
    let form = from.kind.form().ok_or_else(none)?;
    if form.of.id == FLOW_NOISE.id {
        let (own, heard) = flowing::noise_of(&form.settings).map_err(sound_error)?;
        let (bands, tones) = own.at(heard);
        return noise(&bands, &tones, length).map_err(sound_error);
    }
    let course = course(s, &form.settings, values)?;
    let sound = match s.chosen("played") {
        "run_up" if course.len() > 1 => run_up(&course, length),
        _ => steady(&[chosen(s, &course)?], length),
    };
    sound.map_err(sound_error)
}

/// The curve of the chart of levels that is asked for, as pressures.
fn course(s: &Settings, from: &Settings, values: &Values) -> Result<Vec<Tone>, AnalysisError> {
    let lines = match values {
        Values::Form(v) => v.charts.get("levels").map_or(&[][..], Vec::as_slice),
        _ => &[],
    };
    let place = s.count("place");
    let Some((_, points)) = lines.get(place - 1) else {
        return Err(refused(match lines.len() {
            0 => "that study has no curve of levels: put a Microphone in it".to_owned(),
            1 => "that study has only one curve of levels".to_owned(),
            n => format!("that study has only {n} curves of levels"),
        }));
    };
    let reference = match from.chosen("medium") {
        "air" => IN_AIR,
        _ => IN_LIQUID,
    };
    let is_weighted = from.is_on("weighted");
    let tone = |&[frequency, level]: &[f64; 2]| {
        let ear = if is_weighted {
            a_weighting(frequency)
        } else {
            0.0
        };
        Tone {
            frequency,
            peak: SQRT_2 * reference * 10f64.powf(0.05 * (level - ear)),
        }
    };
    let heard = points.iter().filter(|p| p[0] > 0.0);
    let mut out: Vec<Tone> = heard.map(tone).collect();
    out.dedup_by(|b, a| b.frequency <= a.frequency);
    Ok(out)
}

/// The tone asked for; 0 Hz: the one the ear takes as the loudest.
fn chosen(s: &Settings, course: &[Tone]) -> Result<Tone, AnalysisError> {
    let frequency = s.get("frequency");
    let ([first, ..], [.., last]) = (course, course) else {
        return Err(refused("that study has no frequency above zero"));
    };
    if frequency == 0.0 || course.len() == 1 {
        let loud = |t: &Tone| 20.0 * t.peak.log10() + a_weighting(t.frequency);
        let most = course.iter().max_by(|a, b| loud(a).total_cmp(&loud(b)));
        return Ok(*most.unwrap_or(first));
    }
    if !(first.frequency..=last.frequency).contains(&frequency) {
        return Err(refused(format!(
            "that study goes from {:.1} to {:.1} Hz, which does not hold {frequency:.1} Hz",
            first.frequency, last.frequency
        )));
    }
    let next = course.partition_point(|t| t.frequency < frequency).max(1);
    let (a, b) = (course[next - 1], course[next]);
    let part = (frequency - a.frequency) / (b.frequency - a.frequency);
    Ok(Tone {
        frequency,
        peak: a.peak + part * (b.peak - a.peak),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, FormValues, ROOM_SOUND};

    fn of(settings: &[(&str, f64)], levels: Vec<[f64; 2]>) -> Result<Vec<Tone>, AnalysisError> {
        let mut own = Filled::usual(&JUDGED_SOUND);
        for (id, v) in settings {
            own = own.with(id, *v).unwrap();
        }
        let from = Filled::usual(&ROOM_SOUND).with("weighted", 1.0).unwrap();
        let v = FormValues::of(&ROOM_SOUND).chart("levels", vec![("mean".into(), levels)]);
        let all = course(&own.settings, &from.settings, &Values::Form(v))?;
        Ok(vec![chosen(&own.settings, &all)?])
    }

    #[test]
    fn a_level_becomes_its_pressure_again() {
        let levels = || vec![[100.0, 74.0 - 19.145], [1000.0, 93.979], [2000.0, 80.0]];
        let loudest = of(&[], levels()).unwrap()[0];
        // 1 Pa as a mean square root.
        assert_eq!(loudest.frequency, 1000.0);
        assert!((loudest.peak - SQRT_2).abs() < 1e-3, "{loudest:?}");
        // Without the weight of the ear, 74 dB at 100 Hz.
        let low = of(&[("frequency", 100.0)], levels()).unwrap()[0];
        assert!((low.peak / (0.1 * SQRT_2) - 1.0).abs() < 3e-3, "{low:?}");
        assert!(of(&[("frequency", 50.0)], levels()).is_err());
        assert!(of(&[("place", 2.0)], levels()).is_err());
    }
}
