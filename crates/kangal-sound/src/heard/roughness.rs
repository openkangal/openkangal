// SPDX-License-Identifier: AGPL-3.0-or-later
//! How rough a sound is, asper: the model of P. Daniel and R. Weber, Acustica
//! 83 (1997) 113. Lines of the spectrum excite the places of the ear; how far
//! the excitation of each place swings, and whether its neighbours swing with
//! it, makes the roughness. Design: `docs/design/heard-sound.md`, "Roughness".

use super::ear_tables::{bark, beats, quiet, to_inner_ear, weight, FASTEST_BEATS};
use super::lengths::{smooth, Turns};
use super::over_time::above;
use super::Signal;
use crate::levels::IN_AIR;
use crate::SoundError;
use kangal_linsolve::{c64, in_parallel};
use std::f64::consts::{SQRT_2, TAU};
use std::sync::Mutex;

/// Of one piece and from one to the next, s.
const PIECE: f64 = 0.2;
const STEP: f64 = 0.1;
/// Places half a Bark apart, the first at 0.5 Bark.
const PLACES: usize = 47;
/// Makes the tone of 1 kHz at 60 dB that swells 70 times a second 1 asper.
const UNIT: f64 = 0.25;

#[derive(Clone, Debug, PartialEq)]
pub struct Roughness {
    /// The mean over the whole, asper.
    pub mean: f64,
    /// What is passed in a tenth of the time, asper.
    pub passed: f64,
    /// Time (the middle of each piece), asper.
    pub course: Vec<[f64; 2]>,
}

pub fn roughness(
    sound: &Signal,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Roughness, SoundError> {
    sound.check()?;
    let own = sound.values.len();
    let n = smooth(((PIECE * sound.rate).round() as usize).min(own));
    let turns = Turns::new(n);
    let step = ((STEP * sound.rate).round() as usize).max(1);
    let count = (own - n) / step + 1;
    let course = Mutex::new(vec![[0.0; 2]; count]);
    in_parallel((0..count).collect(), |i: usize| {
        if stopped() {
            return;
        }
        let first = i * step;
        let asper = of_piece(&sound.values[first..first + n], sound.rate, &turns);
        let middle = (first as f64 + 0.5 * n as f64) / sound.rate;
        course.lock().expect("no piece panics")[i] = [middle, asper];
    });
    if stopped() {
        return Err(SoundError::Stopped);
    }
    let course = course.into_inner().expect("no piece panics");
    let all = || course.iter().map(|c| c[1]);
    Ok(Roughness {
        mean: all().sum::<f64>() / count as f64,
        passed: above(all(), 0.1),
        course,
    })
}

/// A line of the spectrum that is heard.
struct Line {
    k: usize,
    size: c64,
    bark: f64,
    level: f64,
    /// How fast it fades towards higher places, dB/Bark.
    slope: f64,
}

impl Line {
    /// The places it lies between, from 0; one below the first is -1.
    fn beside(&self) -> [isize; 2] {
        let at = 2.0 * self.bark;
        [at.floor() as isize - 1, at.ceil() as isize - 1]
    }

    /// Its level at `place`, dB; nothing when nobody hears it there.
    fn level_at(&self, place: isize) -> Option<f64> {
        let [low, high] = self.beside();
        let at = 0.5 * (place + 1) as f64;
        let level = if place <= low {
            self.level - 27.0 * (self.bark - at)
        } else if place >= high {
            self.level + self.slope * (at - self.bark)
        } else {
            return None;
        };
        (level > quiet(at)).then_some(level)
    }

    /// The part of its size that `place` feels: the whole beside it, else
    /// what the next place nearer to it gets.
    fn part_at(&self, place: isize) -> f64 {
        let [low, high] = self.beside();
        if place == low || place == high {
            return 1.0;
        }
        let nearer = match high > place {
            true => (place + 1).min(PLACES as isize - 1),
            false => (place - 1).max(0),
        };
        let level = self.level_at(nearer);
        level.map_or(0.0, |l| 10f64.powf(0.05 * (l - self.level)))
    }
}

fn lines(values: &[f64], rate: f64, turns: &Turns) -> Vec<Line> {
    let n = values.len();
    let window = |i: usize| {
        let at = TAU * i as f64 / (n - 1).max(1) as f64;
        0.42 - 0.5 * at.cos() + 0.08 * (2.0 * at).cos()
    };
    let whole: f64 = (0..n).map(window).sum();
    let each = values.iter().enumerate();
    let own: Vec<c64> = each.map(|(i, v)| c64::new(v * window(i), 0.0)).collect();
    let all = turns.transform(&own);
    let line = |k: usize| {
        let frequency = k as f64 * rate / n as f64;
        let bark = bark(frequency);
        let ear = 10f64.powf(0.05 * to_inner_ear(bark));
        let size = all[k] * (SQRT_2 * ear / whole);
        let level = 20.0 * (size.norm() / IN_AIR).log10();
        (level > quiet(bark)).then(|| Line {
            k,
            size,
            bark,
            level,
            slope: (-24.0 - 230.0 / frequency + 0.2 * level).min(0.0),
        })
    };
    (1..n / 2).filter_map(line).collect()
}

/// How a place swings: the lines of its beats with their weights, and the
/// root of their mean square over the mean excitation, 1 at most.
struct Swing {
    lines: Vec<c64>,
    depth: f64,
}

fn swing(place: usize, own: &[Line], n: usize, rate: f64, turns: &Turns) -> Swing {
    let none = Swing {
        lines: Vec::new(),
        depth: 0.0,
    };
    // Backwards: the conjugate of the transform of the conjugate; only the
    // real part is needed.
    let mut x = vec![c64::default(); n];
    let mut is_felt = false;
    for l in own {
        let part = l.part_at(place as isize);
        if part > 0.0 {
            x[l.k] = l.size.conj() * part;
            is_felt = true;
        }
    }
    if !is_felt {
        return none;
    }
    let wave = turns.transform(&x);
    let excited: Vec<f64> = wave.iter().map(|v| v.re.abs()).collect();
    let mean = excited.iter().sum::<f64>() / n as f64;
    if !(mean > 0.0) {
        return none;
    }
    let swings: Vec<c64> = excited.iter().map(|e| c64::new(e - mean, 0.0)).collect();
    let swings = turns.transform(&swings);
    let last = ((FASTEST_BEATS * n as f64 / rate) as usize + 1).min(n / 2);
    let weighted = |k: usize| swings[k] * beats(place, k as f64 * rate / n as f64);
    let lines: Vec<c64> = (2..last).map(weighted).collect();
    // Twice the real part of the way back: half the square of 2/n times each.
    let square: f64 = lines.iter().map(|l| l.norm_sqr()).sum();
    let root = (2.0 * square).sqrt() / n as f64;
    Swing {
        depth: (root / mean).min(1.0),
        lines,
    }
}

/// Do the two swing together? 1: they do; 0: not at all.
fn together(a: &Swing, b: &Swing) -> f64 {
    let square = |s: &Swing| s.lines.iter().map(|l| l.norm_sqr()).sum::<f64>();
    let both = (square(a) * square(b)).sqrt();
    if !(both > 0.0) {
        return 0.0;
    }
    let own = a.lines.iter().zip(&b.lines);
    own.map(|(a, b)| (a * b.conj()).re).sum::<f64>() / both
}

fn of_piece(values: &[f64], rate: f64, turns: &Turns) -> f64 {
    let n = values.len();
    let heard = lines(values, rate, turns);
    if heard.is_empty() {
        return 0.0;
    }
    let all: Vec<Swing> = (0..PLACES)
        .map(|i| swing(i, &heard, n, rate, turns))
        .collect();
    let pairs = all.iter().zip(&all[2..]);
    let pairs: Vec<f64> = pairs.map(|(a, b)| together(a, b)).collect();
    // A neighbour that is not there does not count.
    let pair = |i: Option<usize>| i.and_then(|i| pairs.get(i)).copied().unwrap_or(1.0);
    let of = |(i, s): (usize, &Swing)| {
        let own = s.depth * pair(Some(i)) * pair(i.checked_sub(2));
        weight(0.5 * (i + 1) as f64) * own * own
    };
    UNIT * all.iter().enumerate().map(of).sum::<f64>()
}

#[cfg(test)]
#[path = "roughness_tests.rs"]
mod tests;
