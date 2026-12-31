// SPDX-License-Identifier: AGPL-3.0-or-later
//! The spectrum of a sound, over the whole of it. Design:
//! `docs/design/heard-sound.md`, "Spectrum".

use super::fourier::of_real;
use super::signal::Signal;
use std::f64::consts::TAU;

/// The mean energy at each frequency, from pieces that overlap by half under
/// Hann's window.
#[derive(Clone, Debug)]
pub struct Spectrum {
    /// From one line to the next, Hz.
    pub line: f64,
    /// Pa² of each line; all together are the mean square of the sound.
    pub energy: Vec<f64>,
}

/// The lines should not be farther apart than this, Hz.
const FINE: f64 = 1.5;

/// The energies of the lines of one piece, filled up to `length` with zeros.
fn piece(values: &[f64], length: usize) -> Vec<f64> {
    let count = values.len();
    let window = |i: usize| 0.5 - 0.5 * (TAU * (i as f64 + 0.5) / count as f64).cos();
    let each = values.iter().enumerate();
    let own: Vec<f64> = each.map(|(i, v)| v * window(i)).collect();
    // The mean square of the window is 3/8.
    let by = 1.0 / (0.375 * count as f64 * length as f64);
    let lines = of_real(&own, length);
    (0..=length / 2)
        .map(|k| {
            // The other half has the same.
            let twice = if k == 0 || k == length / 2 { 1.0 } else { 2.0 };
            twice * by * lines[k].norm_sqr()
        })
        .collect()
}

pub fn spectrum(sound: &Signal) -> Spectrum {
    let own = sound.values.len();
    let mut count = (sound.rate / FINE).ceil() as usize;
    count = count.next_power_of_two();
    while count > own && count > 2 {
        count /= 2;
    }
    let mut energy = vec![0.0; count / 2 + 1];
    let last = own.saturating_sub(count);
    let step = (count / 2).max(1);
    let begins: Vec<usize> = (0..=last / step).map(|i| i * step).collect();
    for b in &begins {
        let lines = piece(&sound.values[*b..(*b + count).min(own)], count);
        energy.iter_mut().zip(lines).for_each(|(e, l)| *e += l);
    }
    energy.iter_mut().for_each(|e| *e /= begins.len() as f64);
    Spectrum {
        line: sound.rate / count as f64,
        energy,
    }
}

impl Spectrum {
    /// The energy from `low` up to `high` Hz; a line on the border counts by
    /// the part of it inside.
    pub fn between(&self, low: f64, high: f64) -> f64 {
        let part = |k: usize| {
            let middle = k as f64 * self.line;
            let (a, b) = (middle - 0.5 * self.line, middle + 0.5 * self.line);
            ((b.min(high) - a.max(low)) / self.line).clamp(0.0, 1.0)
        };
        let first = (low / self.line).floor().max(0.0) as usize;
        let last = ((high / self.line).ceil() as usize + 1).min(self.energy.len());
        (first..last).map(|k| part(k) * self.energy[k]).sum()
    }
}
