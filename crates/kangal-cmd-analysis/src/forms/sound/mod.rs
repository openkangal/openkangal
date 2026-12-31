// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of sound in the window (docs/design/sound.md). What they ask
//! for and give is in `kangal-model/src/analysis/forms/sound/`.

mod filled;
mod flowing;
mod judged;
mod levels;
mod met;
mod modes;
mod narrow;
mod outside;
mod panel;
mod room;
mod sent;
mod tones;
mod words;

pub(super) use filled::WINDOW as FILLED;
pub(super) use flowing::WINDOW as FLOWING;
pub(super) use judged::WINDOW as JUDGED;
pub(super) use met::WINDOW as MET;
pub(super) use modes::WINDOW as MODES;
pub(super) use panel::WINDOW as PANEL;
pub(super) use room::united;
pub(super) use sent::WINDOW as SENT;
pub(super) use tones::WINDOW as TONES;

use crate::analysis::{Settings, Study, StudyForm};
use crate::registry::Registrar;
use kangal_analysis::AnalysisError;
use kangal_sound::Medium;

/// 0 °C in K.
const ZERO: f64 = 273.15;
/// Pa in MPa.
const PASCAL: f64 = 1e-6;
/// N·mm/s in W.
const WATT: f64 = 1e-3;

/// What the studies of sound have in common in the window.
pub(super) fn register(r: &mut Registrar) {
    r.strings(words::TEXT);
    r.strings(narrow::TEXT);
    judged::register(r);
}

/// The number of the largest value.
fn largest(all: &[f64]) -> usize {
    let most = all.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1));
    most.map_or(0, |m| m.0)
}

/// The settings of `study`, one of kind `form`.
fn asked(study: &Study, form: &StudyForm) -> Result<Settings, AnalysisError> {
    let own = study.kind.form().filter(|f| f.of.id == form.id);
    let own = own.ok_or(AnalysisError::BadInput("the settings of the sound"))?;
    Ok(own.settings)
}

/// What the sound runs through, in t/mm³ and mm/s.
fn medium(s: &Settings) -> Medium {
    match s.chosen("medium") {
        // MPa to Pa.
        "air" => Medium::air(s.get("air_temperature") - ZERO, 1e6 * s.get("air_pressure")),
        "water" => Medium::water(s.get("water_temperature") - ZERO),
        // mm/s to m/s.
        _ => Medium::new(s.get("density"), 1e-3 * s.get("speed")),
    }
    .in_mm()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, ROOM_MODES};

    #[test]
    fn the_medium_comes_in_units_of_millimetres() {
        let usual = Filled::usual(&ROOM_MODES);
        let air = medium(&usual.settings);
        assert!((air.speed / 343_200.0 - 1.0).abs() < 1e-3, "{air:?}");
        assert!((air.density / 1.204e-12 - 1.0).abs() < 1e-3, "{air:?}");
        let own = usual.with("medium", 2.0).unwrap();
        let own = own.with("density", 800.0).unwrap();
        let own = medium(&own.with("speed", 1.3e6).unwrap().settings);
        assert!((own.density / 8e-10 - 1.0).abs() < 1e-12);
        assert!((own.speed / 1.3e6 - 1.0).abs() < 1e-12);
    }
}
