// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sounds made from what a study found: a steady tone or several, a run
//! through a range of frequencies, a noise with given bands. Design:
//! `docs/design/heard-sound.md`, "Sounds from results".

use super::fourier::transform;
use super::Signal;
use crate::levels::Band;
use crate::SoundError;
use kangal_linsolve::c64;
use std::f64::consts::TAU;

const RATE: f64 = 48_000.0;
/// It swells and dies away in this time, s, so that it does not click.
const SOFT: f64 = 0.02;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    /// Hz.
    pub frequency: f64,
    /// How far the pressure swings, Pa.
    pub peak: f64,
}

fn count(length: f64) -> Result<usize, SoundError> {
    if !(super::SHORTEST..=super::LONGEST).contains(&length) {
        return Err(SoundError::BadValue(format!("a sound of {length} s")));
    }
    Ok((length * RATE) as usize)
}

/// With a soft beginning and end.
fn softly(mut values: Vec<f64>) -> Signal {
    let wide = ((SOFT * RATE) as usize).min(values.len() / 2);
    let last = values.len() - 1;
    for i in 0..wide {
        let by = 0.5 - 0.5 * (0.5 * TAU * i as f64 / wide as f64).cos();
        values[i] *= by;
        values[last - i] *= by;
    }
    Signal { rate: RATE, values }
}

/// All `tones` at once for `length` s. Those nobody hears are left out.
pub fn steady(tones: &[Tone], length: f64) -> Result<Signal, SoundError> {
    let n = count(length)?;
    let mut values = vec![0.0; n];
    for (k, t) in tones.iter().enumerate() {
        if !(t.frequency > 0.0 && t.peak.is_finite()) {
            return Err(SoundError::BadValue("a tone".into()));
        }
        if t.frequency >= 0.45 * RATE {
            continue;
        }
        // Not all at their largest at the same moment.
        let phase = 0.5 * TAU * (k * k) as f64 / tones.len() as f64;
        for (i, v) in values.iter_mut().enumerate() {
            *v += t.peak * (TAU * t.frequency * i as f64 / RATE + phase).sin();
        }
    }
    Ok(softly(values))
}

/// A machine that runs up: one tone through all frequencies of `course`
/// (rising, each with the size of the pressure there), the same time for
/// each octave.
pub fn run_up(course: &[Tone], length: f64) -> Result<Signal, SoundError> {
    let n = count(length)?;
    let rises = course.windows(2).all(|w| w[0].frequency < w[1].frequency);
    let good = course
        .iter()
        .all(|t| t.frequency > 0.0 && t.peak.is_finite());
    let ([first, ..], true, true) = (course, rises, good) else {
        return Err(SoundError::BadValue("a run through frequencies".into()));
    };
    let last = course[course.len() - 1];
    let octaves = (last.frequency / first.frequency).ln();
    let (mut at, mut phase) = (0, 0.0);
    let values = (0..n).map(|i| {
        let f = first.frequency * (octaves * i as f64 / n as f64).exp();
        while at + 2 < course.len() && course[at + 1].frequency <= f {
            at += 1;
        }
        let (a, b) = (course[at], course[(at + 1).min(course.len() - 1)]);
        let part = if b.frequency > a.frequency {
            ((f - a.frequency) / (b.frequency - a.frequency)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        phase += TAU * f / RATE;
        let heard = if f < 0.45 * RATE { 1.0 } else { 0.0 };
        heard * (a.peak + part * (b.peak - a.peak)) * phase.sin()
    });
    Ok(softly(values.collect()))
}

/// A noise with the mean square pressure, Pa², of each of `bands`, evenly
/// spread within it, and `tones` in it. The same one each time.
pub fn noise(bands: &[(Band, f64)], tones: &[Tone], length: f64) -> Result<Signal, SoundError> {
    let n = count(length)?;
    let long = n.next_power_of_two();
    let mut x = vec![c64::default(); long];
    let line = RATE / long as f64;
    let mut seed = 1u64;
    let mut chance = || {
        // SplitMix64.
        seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut v = seed;
        v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (v ^ (v >> 31)) as f64 / u64::MAX as f64
    };
    for (band, square) in bands {
        if !(*square >= 0.0 && square.is_finite() && band.low > 0.0 && band.high > band.low) {
            return Err(SoundError::BadValue("a band of a noise".into()));
        }
        let first = (band.low / line).ceil() as usize;
        let end = ((band.high / line).ceil() as usize).min(long / 2);
        if first >= end {
            continue;
        }
        // Lines of random phase and Rayleigh's sizes, as chance makes them.
        let each = (square / (end - first) as f64).sqrt();
        for x in &mut x[first..end] {
            let size = (-(1.0 - chance()).max(1e-300).ln()).sqrt();
            *x += c64::from_polar(size * each * std::f64::consts::SQRT_2, TAU * chance());
        }
    }
    x.iter_mut().for_each(|v| *v *= long as f64);
    transform(&mut x, true);
    let mut values: Vec<f64> = x[..n].iter().map(|v| v.re).collect();
    if !tones.is_empty() {
        let own = steady(tones, length)?;
        values.iter_mut().zip(own.values).for_each(|(v, o)| *v += o);
    }
    Ok(softly(values))
}
