// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pressure over time as the ear takes it: levels, bands over time,
//! loudness, sharpness, roughness, single tones, and sounds made from
//! results to be listened to. Pressures are in Pa and times in s, whatever
//! the units of the rest of the crate. Design: `docs/design/heard-sound.md`.

mod bands;
mod ear_tables;
mod fourier;
mod lengths;
mod loudness;
mod made;
mod orders;
mod over_time;
mod power;
mod roughness;
mod signal;
mod spectrum;
mod steps;
mod tables;
mod tones;
mod unevenness;
mod wave_file;
mod wave_read;

pub use bands::{levels_of_bands, BANDS, MIDDLES};
pub use loudness::{loudness, phon, Field, Loudness};
pub use made::{noise, run_up, steady, Tone};
pub use orders::{orders, AtSpeed, Marks, Orders, MOST_ORDER};
pub use over_time::{over_time, Course};
pub use power::{bother, day_level, dose, power, Around, Power};
pub use roughness::{roughness, Roughness};
pub use signal::{Signal, Weighting};
pub use spectrum::{spectrum, Spectrum};
pub use tones::{tones, HeardTone};
pub use unevenness::{unevenness, Unevenness};
pub use wave_file::write_wave;
pub use wave_read::{is_overloaded, read_wave, Recorded};

use crate::SoundError;

/// Everything that is told of a sound.
#[derive(Clone, Debug)]
pub struct Judged {
    /// Mean levels over the whole, dB: as it is, dB(A), dB(B) and dB(C).
    pub level: f64,
    pub level_a: f64,
    pub level_b: f64,
    pub level_c: f64,
    /// The highest dB(A) with the slow following of an old meter (125 ms).
    pub fast_max: f64,
    /// The same with the slow following (1 s).
    pub slow_max: f64,
    /// The dB(A) passed in 10, 50 and 90 % of the time.
    pub passed: [f64; 3],
    /// The energy of the whole within one second, dB(A).
    pub event: f64,
    /// The dB(A) it is read from: time, level.
    pub fast: Vec<[f64; 2]>,
    /// The highest pressure, dB(C).
    pub peak_c: f64,
    pub course: Course,
    pub roughness: Roughness,
    pub unevenness: Unevenness,
    pub spectrum: Spectrum,
    pub tones: Vec<HeardTone>,
}

/// Shorter sounds cannot be judged, s.
pub const SHORTEST: f64 = 0.1;
/// Longer ones take too long, s.
pub const LONGEST: f64 = 60.0;

/// How slowly a meter follows at "fast", s.
const FAST: f64 = 0.125;

/// Judges the whole of `sound`.
pub fn judge(
    sound: &Signal,
    field: Field,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Judged, SoundError> {
    sound.check()?;
    let length = sound.length();
    if !(SHORTEST..=LONGEST).contains(&length) {
        return Err(SoundError::BadValue(format!(
            "a sound of {length:.3} s (from {SHORTEST} to {LONGEST} s)"
        )));
    }
    let by_a = sound.weighted(Weighting::A);
    let by_c = sound.weighted(Weighting::C);
    let course = over_time(sound, field, stopped)?;
    let spectrum = spectrum(sound);
    let fast = by_a.levels_over_time(FAST);
    // It begins from silence, which is not in the sound.
    let begun = fast.iter().filter(|l| l[0] >= 5.0 * FAST);
    let mut begun: Vec<f64> = begun.map(|l| l[1]).collect();
    if begun.is_empty() {
        begun = fast.iter().map(|l| l[1]).collect();
    }
    let highest = |all: &[[f64; 2]]| all.iter().map(|l| l[1]).fold(f64::NEG_INFINITY, f64::max);
    let largest = |v: &[f64]| v.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
    Ok(Judged {
        level: sound.level(),
        level_a: by_a.level(),
        level_b: sound.weighted(Weighting::B).level(),
        level_c: by_c.level(),
        fast_max: highest(&fast),
        slow_max: highest(&by_a.levels_over_time(1.0)),
        passed: [0.1, 0.5, 0.9].map(|part| over_time::above(begun.iter().copied(), part)),
        event: by_a.level() + 10.0 * length.log10(),
        fast,
        peak_c: signal::level_of(largest(&by_c.values)),
        roughness: roughness(sound, stopped)?,
        unevenness: unevenness(&course)?,
        tones: tones(&spectrum),
        course,
        spectrum,
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
