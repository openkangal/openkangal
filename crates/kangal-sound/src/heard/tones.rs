// SPDX-License-Identifier: AGPL-3.0-or-later
//! Single tones in a sound and how much they stand out: the tone to noise
//! ratio and the prominence ratio of ECMA-74 (17th edition, 2019), annex D.
//! Design: `docs/design/heard-sound.md`, "Tones".

use super::signal::level_of;
use super::Spectrum;

/// The method holds between these, Hz.
const RANGE: [f64; 2] = [89.1, 11_200.0];
/// A line this much over those around it is looked at, dB.
const OVER: f64 = 6.0;
/// Lines of one tone on either side under Hann's window.
const SIDE: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeardTone {
    /// Hz.
    pub frequency: f64,
    /// dB.
    pub level: f64,
    /// Over the noise in the critical band around it, dB.
    pub over_noise: f64,
    /// The critical band around it over its two neighbours, dB.
    pub prominence: f64,
    /// Does it stand out by the one or the other?
    pub is_prominent: bool,
}

/// The width of the critical band around `f`, Hz (formula D.2).
pub fn critical_band(f: f64) -> f64 {
    25.0 + 75.0 * (1.0 + 1.4 * (f / 1000.0).powi(2)).powf(0.69)
}

/// Its ends (D.4 to D.8).
fn ends(f: f64) -> [f64; 2] {
    let wide = critical_band(f);
    let low = if f < 500.0 {
        f - 0.5 * wide
    } else {
        0.5 * ((wide * wide + 4.0 * f * f).sqrt() - wide)
    };
    [low, low + wide]
}

/// How near a second tone must be to count to the first, Hz (D.15).
fn near(f: f64) -> f64 {
    if f >= 1000.0 {
        f64::INFINITY
    } else {
        21.0 * 10f64.powf(1.2 * (f / 212.0).log10().abs().powf(1.8))
    }
}

/// The level a tone must have to be heard in quiet, dB (E. Terhardt, Hear.
/// Res. 1 (1979) 155).
fn quiet(f: f64) -> f64 {
    let k = f / 1000.0;
    3.64 * k.powf(-0.8) - 6.5 * (-0.6 * (k - 3.3).powi(2)).exp() + 1e-3 * k.powi(4)
}

struct Line {
    at: usize,
    energy: f64,
    noise: f64,
}

/// The tones that can be heard, the one that stands out most first.
pub fn tones(s: &Spectrum) -> Vec<HeardTone> {
    let found = lines(s);
    let place = |l: &Line| l.at as f64 * s.line;
    let width = (2 * SIDE + 1) as f64 * s.line;
    let mut out = Vec::new();
    for (k, own) in found.iter().enumerate() {
        let f = place(own);
        let [low, high] = ends(f);
        let others = found.iter().enumerate().filter(|(i, l)| {
            let there = place(l);
            *i != k && (low..=high).contains(&there)
        });
        let others: Vec<&Line> = others.map(|o| o.1).collect();
        // A stronger one beside it speaks for both.
        let hides = |o: &&&Line| (place(o) - f).abs() < near(f) && o.energy > own.energy;
        if others.iter().any(|o| hides(&o)) {
            continue;
        }
        let close = others.iter().filter(|o| (place(o) - f).abs() < near(f));
        let tone = own.energy + close.map(|o| o.energy).sum::<f64>();
        let taken: f64 = own.energy + others.iter().map(|o| o.energy).sum::<f64>();
        let left = (high - low - width * (1 + others.len()) as f64).max(s.line);
        let middle = s.between(low, high);
        let noise = (middle - taken).max(0.0) * (high - low) / left;
        let [below, over] = beside(f, [low, high]);
        // Below 171.4 Hz the lower band is cut at 20 Hz.
        let wide = if f <= 171.4 {
            100.0 / (low - below).max(1.0)
        } else {
            1.0
        };
        let sides = 0.5 * (s.between(below, low) * wide + s.between(high, over));
        // A clean tone stands out without end: 100 dB is enough.
        let ratio = |a: f64, b: f64| 10.0 * (a / b.max(1e-10 * a)).log10();
        let (over_noise, prominence) = (ratio(tone, noise), ratio(middle, sides));
        let lower = (1000.0 / f).log10().max(0.0);
        out.push(HeardTone {
            frequency: own_frequency(s, own.at),
            level: level_of(own.energy.sqrt()),
            over_noise,
            prominence,
            is_prominent: over_noise >= 8.0 + 8.33 * lower || prominence >= 9.0 + 10.0 * lower,
        });
    }
    out.sort_by(|a, b| b.over_noise.total_cmp(&a.over_noise));
    out
}

/// The outer ends of the critical bands below and above (tables D.2, D.3).
fn beside(f: f64, [low, high]: [f64; 2]) -> [f64; 2] {
    let of = |[a, b, c]: [f64; 3]| a + b * f + c * f * f;
    let below = if f <= 171.4 {
        20.0
    } else if f <= 1600.0 {
        of([-149.5, 1.001, -6.90e-5])
    } else {
        of([6.8, 0.806, -8.20e-6])
    };
    let over = if f <= 1600.0 {
        of([149.5, 1.035, 7.70e-5])
    } else {
        of([3.3, 1.215, 2.16e-5])
    };
    [below.min(low), over.max(high)]
}

/// Lines that stand over those around them, each with the energy of its tone
/// alone.
fn lines(s: &Spectrum) -> Vec<Line> {
    let e = &s.energy;
    let first = ((RANGE[0] / s.line).ceil() as usize).max(4 * SIDE);
    let last = ((RANGE[1] / s.line) as usize).min(e.len().saturating_sub(4 * SIDE));
    let mut out: Vec<Line> = Vec::new();
    for k in first..last {
        let around = &e[k - SIDE..=k + SIDE];
        if e[k] <= 0.0 || around.iter().any(|v| *v > e[k]) {
            continue;
        }
        let sides = e[k - 4 * SIDE..k - SIDE]
            .iter()
            .chain(&e[k + SIDE + 1..k + 4 * SIDE]);
        let noise = sides.clone().sum::<f64>() / sides.count() as f64;
        if e[k] > noise * 10f64.powf(0.1 * OVER) {
            let whole: f64 = around.iter().sum();
            let energy = whole - noise * around.len() as f64;
            // Two lines of the same height are one tone.
            let is_new = out.last().is_none_or(|o| o.at + SIDE < k);
            let is_heard = level_of(energy.max(0.0).sqrt()) > quiet(k as f64 * s.line);
            if is_heard && is_new {
                out.push(Line {
                    at: k,
                    energy,
                    noise,
                });
            }
        }
    }
    // The lines of a noise vary by themselves: only what is well over them.
    out.retain(|l| l.energy > 4.0 * l.noise * (2 * SIDE + 1) as f64 / 2.0);
    out
}

/// Between the lines by the heights of the two beside: with Hann's window the
/// ratio of two neighbours is `(1 + d) / (2 - d)`, `d` the part of a line.
fn own_frequency(s: &Spectrum, at: usize) -> f64 {
    let size = |k: usize| s.energy[k].sqrt();
    let (below, own, over) = (size(at - 1), size(at), size(at + 1));
    let part = if over > below {
        let r = over / own;
        (2.0 * r - 1.0) / (1.0 + r)
    } else {
        let r = below / own;
        -(2.0 * r - 1.0) / (1.0 + r)
    };
    (at as f64 + part.clamp(-0.5, 0.5)) * s.line
}
