// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a recording says beyond the one sound that is judged: its orders over
//! the speed, and the power of a machine from all its microphones
//! (docs/design/heard-sound.md, "Orders" and "Power").

use super::refused;
use crate::analysis::{Settings, Study};
use kangal_analysis::sound::sound_error;
use kangal_analysis::AnalysisError;
use kangal_sound::heard::{
    is_overloaded, orders, power, read_wave, Around, Marks, Orders, Power, Recorded, Signal,
    Weighting,
};

/// A recording with its settings.
pub(super) struct Taken<'a> {
    settings: &'a Settings,
    study: &'a Study,
    own: Recorded,
    /// The pressure a full value stands for, Pa.
    full: f64,
}

impl<'a> Taken<'a> {
    pub(super) fn of(study: &'a Study, settings: &'a Settings) -> Result<Self, AnalysisError> {
        let file = study.recording.as_ref();
        let file = file.ok_or_else(|| refused("choose the file with the recorded sound"))?;
        let mut out = Taken {
            settings,
            study,
            own: read_wave(file.bytes()).map_err(sound_error)?,
            full: settings.get("full_pa"),
        };
        if settings.chosen("full") == "calibrator" {
            let raw = out.raw("channel")?.around_zero();
            let own = raw.cut(settings.get("cal_from"), settings.get("cal_to"));
            let own = own.map_err(sound_error)?;
            let full = own.full_by_calibrator(settings.get("cal_level"));
            out.full = full.map_err(sound_error)?;
        }
        if !(out.full > 0.0) {
            return Err(refused(
                "say which pressure the highest value of the file stands for, or where in it a \
                 calibrator sounds: without it nobody knows how loud the sound was",
            ));
        }
        Ok(out)
    }

    /// The channel whose number setting `id` has, as the file holds it.
    fn raw(&self, id: &str) -> Result<Signal, AnalysisError> {
        let number = self.settings.count(id);
        let values = self.own.channels.get(number - 1);
        let values = values.ok_or_else(|| {
            let count = self.own.channels.len();
            refused(format!(
                "the file has {count} channels and no channel {number}"
            ))
        })?;
        Ok(Signal {
            rate: self.own.rate,
            values: values.clone(),
        })
    }

    /// The piece and the band that are asked for, as pressure.
    fn prepared(&self, raw: Signal) -> Result<Signal, AnalysisError> {
        let s = self.settings;
        let own = raw.around_zero().times(self.full);
        let end = match s.get("cut_to") {
            0.0 => own.length(),
            to => to,
        };
        let own = own.cut(s.get("cut_from"), end).map_err(sound_error)?;
        let (low, high) = (s.get("low"), s.get("high"));
        if low == 0.0 && high == 0.0 {
            return Ok(own);
        }
        let high = if high > 0.0 { high } else { f64::INFINITY };
        if low >= high {
            return Err(refused("the band of the filter ends below its beginning"));
        }
        Ok(own.between(low, high))
    }

    /// The sound that is judged.
    pub(super) fn sound(&self) -> Result<Signal, AnalysisError> {
        self.prepared(self.raw("channel")?)
    }

    pub(super) fn is_overloaded(&self) -> bool {
        let own = self.own.channels.get(self.settings.count("channel") - 1);
        own.is_some_and(|v| is_overloaded(v))
    }

    /// The orders of `sound`, when they are asked for.
    pub(super) fn orders(
        &self,
        sound: &Signal,
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Option<Orders>, AnalysisError> {
        let s = self.settings;
        let marks = match s.chosen("speed") {
            "pulses" => Marks::of_pulses(&self.raw("pulse_channel")?, s.count("per_turn") as u32),
            "table" => Marks::of_speed(&self.study.curve),
            _ => return Ok(None),
        };
        let mut marks = marks.map_err(sound_error)?;
        // Times count from where the sound was cut.
        let from = s.get("cut_from");
        marks.times.iter_mut().for_each(|t| *t -= from);
        let own = orders(sound, &marks, s.count("highest") as f64, stopped);
        own.map(Some).map_err(sound_error)
    }

    /// The power of the machine, when it is asked for: every channel but that
    /// of the pulses is a microphone.
    pub(super) fn power(&self) -> Result<Option<Power>, AnalysisError> {
        let s = self.settings;
        if !s.is_on("power") {
            return Ok(None);
        }
        let pulses = match s.chosen("speed") {
            "pulses" => s.count("pulse_channel"),
            _ => 0,
        };
        let mut levels = Vec::new();
        for (i, values) in self.own.channels.iter().enumerate() {
            if i + 1 == pulses {
                continue;
            }
            let raw = Signal {
                rate: self.own.rate,
                values: values.clone(),
            };
            levels.push(self.prepared(raw)?.weighted(Weighting::A).level());
        }
        let given = |id: &str| Some(s.get(id)).filter(|v| *v > 0.0);
        let around = Around {
            surface: s.get("surface"),
            silent: given("silent"),
            swallowed: given("swallowed"),
            // Air as it usually is: what a rare day differs is under 0.3 dB.
            impedance: 400.0,
        };
        power(&levels, &around).map(Some).map_err(sound_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Analysis, Filled, Recording, StudyKind, JUDGED_SOUND};
    use kangal_sound::heard::{steady, write_wave, Tone};

    fn with(settings: &[(&str, f64)], file: Vec<u8>) -> Study {
        let mut own = Filled::usual(&JUDGED_SOUND).with("source", 2.0).unwrap();
        for (id, v) in settings {
            own = own.with(id, *v).unwrap();
        }
        let mut a = Analysis::default();
        let id = a.new_study(StudyKind::Form(own), None).unwrap();
        let mut study = a.study(id).unwrap().clone();
        study.recording = Some(Recording::new("a.wav".into(), file));
        study
    }

    fn settings(study: &Study) -> Settings {
        study.kind.form().unwrap().settings
    }

    /// A tone of 94 dB, written and read: as loud as before.
    #[test]
    fn a_written_sound_is_read_as_loud_as_it_was() {
        let tone = Tone {
            frequency: 1000.0,
            peak: std::f64::consts::SQRT_2,
        };
        let sound = steady(&[tone], 2.0).unwrap();
        let (bytes, full) = write_wave(&sound).unwrap();
        let level = |own: &[(&str, f64)]| {
            let study = with(own, bytes.clone());
            let s = settings(&study);
            let taken = Taken::of(&study, &s)?;
            Ok::<f64, AnalysisError>(taken.sound()?.level())
        };
        assert!((level(&[("full_pa", full)]).unwrap() - sound.level()).abs() < 0.02);
        // It is its own calibrator.
        let by_tone = [("full", 1.0), ("cal_level", 94.0), ("cal_to", 2.0)];
        assert!((level(&by_tone).unwrap() - 93.98).abs() < 0.1);
        let why = level(&[]).unwrap_err().to_string();
        assert!(why.contains("how loud"), "{why}");
        assert!(level(&[("full_pa", 1.0), ("channel", 2.0)]).is_err());
        assert!(level(&[("full_pa", 1.0), ("low", 500.0), ("high", 100.0)]).is_err());
    }

    #[test]
    fn one_microphone_gives_a_power() {
        let tone = Tone {
            frequency: 1000.0,
            peak: 0.02 * std::f64::consts::SQRT_2,
        };
        let (bytes, full) = write_wave(&steady(&[tone], 1.0).unwrap()).unwrap();
        let study = with(
            &[("full_pa", full), ("power", 1.0), ("surface", 10.0)],
            bytes,
        );
        let s = settings(&study);
        let own = Taken::of(&study, &s).unwrap().power().unwrap().unwrap();
        // 60 dB on 10 m²; the soft ends take a little.
        assert!((own.level - 70.0).abs() < 0.2, "{own:?}");
    }
}
