// SPDX-License-Identifier: AGPL-3.0-or-later
//! Slow beats of a sound, heard as fluctuation (H. Fastl and E. Zwicker,
//! Psychoacoustics, 3rd ed., Springer 2007, chapter 10); the fast ones are
//! roughness (`roughness.rs`). Design: `docs/design/heard-sound.md`,
//! "Fluctuation".

use super::fourier::of_real;
use super::loudness::Field;
use super::over_time::{above, over_time, Course};
use super::Signal;
use crate::SoundError;
use std::f64::consts::TAU;
use std::sync::OnceLock;

/// Beats looked for, Hz.
const BEATS: [f64; 2] = [0.5, 240.0];
/// Places that feel less than this, sone/Bark, have no part in it; less than
/// `QUIET` counts as `QUIET`.
const FELT: f64 = 0.02;
const QUIET: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unevenness {
    /// 1 vacil: a tone of 1 kHz at 60 dB that swells 4 times a second between
    /// nothing and twice its size.
    pub fluctuation: f64,
    /// The beats that carry most, Hz; zero: there are none.
    pub beats: f64,
}

/// Before it is counted in its unit.
struct Raw {
    beats: f64,
    slow: f64,
}

/// Of the whole but its first and last bits, where it begins and ends.
pub fn unevenness(course: &Course) -> Result<Unevenness, SoundError> {
    let raw = raw(course);
    let unit = unit()?;
    Ok(Unevenness {
        fluctuation: raw.slow / unit,
        beats: raw.beats,
    })
}

/// The sound the unit is defined by, measured once.
fn unit() -> Result<f64, SoundError> {
    static UNIT: OnceLock<f64> = OnceLock::new();
    if let Some(known) = UNIT.get() {
        return Ok(*known);
    }
    let sound = swelling(1000.0, 60.0, 4.0, 1.0, 2.0);
    let own = raw(&over_time(&sound, Field::Free, &|| false)?).slow;
    Ok(*UNIT.get_or_init(|| own))
}

/// A tone of `level` dB that swells `beats` times a second by the part
/// `depth`.
pub(super) fn swelling(tone: f64, level: f64, beats: f64, depth: f64, length: f64) -> Signal {
    let rate = 48_000.0;
    let size = crate::levels::IN_AIR * 10f64.powf(0.05 * level) * std::f64::consts::SQRT_2;
    let at = |i: usize| {
        let t = i as f64 / rate;
        size * (1.0 + depth * (TAU * beats * t).sin()) * (TAU * tone * t).sin()
    };
    Signal {
        rate,
        values: (0..(length * rate) as usize).map(at).collect(),
    }
}

fn raw(course: &Course) -> Raw {
    let count = course.specific.len();
    let own = &course.specific[count * 3 / 20..count - count / 20];
    let none = Raw {
        beats: 0.0,
        slow: 0.0,
    };
    let Some((beats, share)) = beats(own, course.step) else {
        return none;
    };
    // How far each place swings, as a level.
    let mut depth = 0.0;
    for place in 0..own[0].len() {
        let of = || own.iter().map(move |s| s[place]);
        let high = above(of(), 0.01);
        if high > FELT {
            depth += 0.1 * 20.0 * (high / above(of(), 0.99).max(QUIET)).log10();
        }
    }
    // Chance swings of a noise are no beats.
    let depth = depth * share.sqrt();
    if depth < 1e-3 {
        return none;
    }
    Raw {
        beats,
        slow: depth / (beats / 4.0 + 4.0 / beats),
    }
}

/// The strongest line of the whole loudness over the time and its share of
/// all that changes.
fn beats(own: &[Vec<f64>], step: f64) -> Option<(f64, f64)> {
    let count = own.len();
    let whole: Vec<f64> = own.iter().map(|s| s.iter().sum()).collect();
    let mean = whole.iter().sum::<f64>() / count.max(1) as f64;
    let window = |i: usize| 0.5 - 0.5 * (TAU * (i as f64 + 0.5) / count as f64).cos();
    let each = whole.iter().enumerate();
    let swing: Vec<f64> = each.map(|(i, v)| (v - mean) * window(i)).collect();
    let length = (4 * count.max(1)).next_power_of_two();
    let lines = of_real(&swing, length);
    let line = 1.0 / (length as f64 * step);
    // Two beats must fit in.
    let least = BEATS[0].max(2.0 / (count as f64 * step));
    let looked: Vec<(f64, f64)> = (0..length / 2)
        .map(|k| (k as f64 * line, lines[k].norm_sqr()))
        .filter(|l| (least..=BEATS[1]).contains(&l.0))
        .collect();
    let all: f64 = looked.iter().map(|l| l.1).sum();
    let most = looked.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    if !(all > 1e-12 * mean * mean) {
        return None;
    }
    let wide = 2.5 / (count as f64 * step);
    let near = looked.iter().filter(|l| (l.0 - most.0).abs() <= wide);
    Some((most.0, near.map(|l| l.1).sum::<f64>() / all))
}
