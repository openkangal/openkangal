// SPDX-License-Identifier: AGPL-3.0-or-later
//! How strongly a number swings at each frequency: the mean over pieces that overlap by half
//! and fade in and out (Welch 1967).

use glam::DVec2;
use std::f64::consts::{PI, TAU};

/// Fewer pieces than this tell nothing.
const FEWEST: usize = 8;
/// Lines of a piece, at least.
const SHORTEST: usize = 32;
/// Nothing faster than so many of the longest steps is shown.
const STEPS: f64 = 10.0;
/// Lines beside its highest one that belong to a tone.
const BESIDE: usize = 3;
/// A line this many times above the ground is a tone.
const TONE: f64 = 20.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spectrum {
    /// Hz from line to line.
    pub width: f64,
    /// The square of the number per Hz, from frequency 0 on.
    pub density: Vec<f64>,
    pub pieces: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tone {
    /// Hz.
    pub frequency: f64,
    /// Root of the mean square.
    pub strength: f64,
}

/// `values` at times that are alike, by a cubic through the four neighbours of each: the step,
/// and the values from the first time on. `None`: there are less than four.
pub(super) fn even(times: &[f64], values: &[f64]) -> Option<(f64, Vec<f64>)> {
    if times.len() < 4 {
        return None;
    }
    let mut steps: Vec<f64> = times.windows(2).map(|t| t[1] - t[0]).collect();
    // Most of the steps are longer.
    let few = steps.len() / 20;
    let step = *steps.select_nth_unstable_by(few, f64::total_cmp).1;
    let last = times[times.len() - 1];
    let count = ((last - times[0]) / step + 1e-6).floor() as usize + 1;
    if !(step > 0.0 && step.is_finite()) {
        return None;
    }
    let mut near = 0;
    let one = |i: usize| {
        let at = (times[0] + step * i as f64).min(last);
        while near + 2 < times.len() && times[near + 1] <= at {
            near += 1;
        }
        let first = near.saturating_sub(1).min(times.len() - 4);
        let own = first..first + 4;
        own.clone()
            .map(|a| {
                let others = own.clone().filter(|b| *b != a);
                let part = others.map(|b| (at - times[b]) / (times[a] - times[b]));
                values[a] * part.product::<f64>()
            })
            .sum()
    };
    Some((step, (0..count).map(one).collect()))
}

impl Spectrum {
    /// `None`: the course is too short.
    pub fn of(times: &[f64], values: &[f64]) -> Option<Spectrum> {
        let (step, v) = even(times, values)?;
        // The largest power of two that leaves enough pieces.
        let most = 2 * v.len() / (FEWEST + 1);
        if most < SHORTEST {
            return None;
        }
        let n = 1usize << most.ilog2();
        let window: Vec<f64> = (0..n)
            .map(|j| 0.5 - 0.5 * (TAU * j as f64 / n as f64).cos())
            .collect();
        let squares: f64 = window.iter().map(|w| w * w).sum();
        let mut density = vec![0.0; n / 2 + 1];
        let mut pieces = 0;
        for first in (0..=v.len() - n).step_by(n / 2) {
            let piece = &v[first..first + n];
            let mean = piece.iter().sum::<f64>() / n as f64;
            let own = piece.iter().zip(&window);
            let mut z: Vec<DVec2> = own.map(|(y, w)| DVec2::new((y - mean) * w, 0.0)).collect();
            turned(&mut z);
            for (d, z) in density.iter_mut().zip(&z) {
                *d += z.length_squared();
            }
            pieces += 1;
        }
        let scale = 2.0 * step / (squares * pieces as f64);
        density.iter_mut().for_each(|d| *d *= scale);
        density[0] *= 0.5;
        density[n / 2] *= 0.5;
        let width = 1.0 / (n as f64 * step);
        // What the longest steps cannot follow.
        let longest = times
            .windows(2)
            .map(|t| t[1] - t[0])
            .fold(0.0, kangal_field::larger);
        let shown = (1.0 / (STEPS * longest * width)).floor() as usize + 1;
        density.truncate(shown.max(2));
        Some(Spectrum {
            width,
            density,
            pieces,
        })
    }

    /// The part by which each line may be off.
    pub fn doubt(&self) -> f64 {
        1.03 / (self.pieces as f64).sqrt()
    }

    pub fn frequency(&self, line: usize) -> f64 {
        self.width * line as f64
    }

    /// The strongest tone; `None`: no line stands out.
    pub fn tone(&self) -> Option<Tone> {
        let g = &self.density;
        // The lines next to frequency 0 hold what creeps.
        let lines = BESIDE - 1..g.len().saturating_sub(BESIDE);
        let top = lines.max_by(|a, b| g[*a].total_cmp(&g[*b]))?;
        let mut all = g[1..].to_vec();
        let half = all.len() / 2;
        // Lines of mere noise are spread so that their middle one is this much below the mean.
        let ground = *all.select_nth_unstable_by(half, f64::total_cmp).1 / 2.0f64.ln();
        if g[top] <= TONE * ground || g[top] <= 0.0 {
            return None;
        }
        let near = top.saturating_sub(BESIDE)..(top + BESIDE + 1).min(g.len());
        let area: f64 = near.map(|i| g[i] - ground).sum::<f64>() * self.width;
        // A parabola through the logarithms of the three highest.
        let [low, high] = [top - 1, top + 1].map(|i| (g[i].max(f64::MIN_POSITIVE) / g[top]).ln());
        let aside = 0.5 * (high - low) / -(low + high);
        let aside = if aside.is_finite() {
            aside.clamp(-0.5, 0.5)
        } else {
            0.0
        };
        Some(Tone {
            frequency: self.width * (top as f64 + aside),
            strength: area.max(0.0).sqrt(),
        })
    }
}

/// Sums of `z` turned with each of its frequencies, in its place; as many as a power of two.
fn turned(z: &mut [DVec2]) {
    let n = z.len();
    if n < 2 {
        return;
    }
    let bits = n.ilog2();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            z.swap(i, j);
        }
    }
    let mut half = 1;
    while half < n {
        for k in 0..half {
            let turn = DVec2::from_angle(-PI * k as f64 / half as f64);
            for a in (k..n).step_by(2 * half) {
                let there = turn.rotate(z[a + half]);
                z[a + half] = z[a] - there;
                z[a] += there;
            }
        }
        half *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_is_that_of_the_sum() {
        let y = |j: usize| DVec2::new((j * j % 7) as f64, (j % 3) as f64);
        let mut z: Vec<DVec2> = (0..16).map(y).collect();
        turned(&mut z);
        for (m, z) in z.iter().enumerate() {
            let one = |j: usize| DVec2::from_angle(-TAU * (j * m) as f64 / 16.0).rotate(y(j));
            let sum: DVec2 = (0..16).map(one).sum();
            assert!((sum - *z).length() < 1e-12, "{m}: {sum} {z}");
        }
    }

    /// Even chances from 0 to 1 after a counter: the same on every computer.
    fn chance(seed: &mut u64) -> f64 {
        *seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A tone of 2 at 50.3 Hz in noise of 0.5: the ground is twice its square times the step.
    #[test]
    fn a_tone_stands_out_of_noise() {
        let mut seed = 3;
        let mut noise = || {
            let (a, b) = (1.0 - chance(&mut seed), chance(&mut seed));
            0.5 * (-2.0 * a.ln()).sqrt() * (TAU * b).cos()
        };
        let times: Vec<f64> = (0..65_536).map(|i| 1e-3 * f64::from(i)).collect();
        let values: Vec<f64> = (times.iter())
            .map(|t| 3.0 + 2.0 * (TAU * 50.3 * t + 0.4).sin() + noise())
            .collect();
        let s = Spectrum::of(&times, &values).unwrap();
        assert!(
            s.pieces >= FEWEST && s.width < 0.2,
            "{} {}",
            s.pieces,
            s.width
        );
        let tone = s.tone().unwrap();
        assert!((tone.frequency - 50.3).abs() < 0.1 * s.width, "{tone:?}");
        assert!((tone.strength - 2.0f64.sqrt()).abs() < 0.02, "{tone:?}");
        let far = &s.density[s.density.len() / 2 + 20..];
        let ground = far.iter().sum::<f64>() / far.len() as f64;
        assert!((ground / 5.0e-4 - 1.0).abs() < 0.1, "{ground}");
        // Ten steps in a swing at least.
        assert!(s.frequency(s.density.len() - 1) <= 100.0 + 1e-9);
        assert_eq!(Spectrum::of(&times[..100], &values[..100]), None);
    }

    /// Steps of unlike length: a slow swing comes out as with steps alike.
    #[test]
    fn unlike_steps_are_made_even() {
        let mut times = vec![0.0];
        for i in 0..4000 {
            let last = times[times.len() - 1];
            times.push(last + 1e-3 * (1.0 + 0.4 * (0.1 * f64::from(i)).sin()));
        }
        let values: Vec<f64> = times.iter().map(|t| (TAU * 20.0 * t).sin()).collect();
        let (step, v) = even(&times, &values).unwrap();
        for (i, v) in v.iter().enumerate() {
            let exact = (TAU * 20.0 * step * i as f64).sin();
            assert!((v - exact).abs() < 1e-3, "{i}: {v} {exact}");
        }
        let tone = Spectrum::of(&times, &values).unwrap().tone().unwrap();
        assert!((tone.frequency - 20.0).abs() < 0.2, "{tone:?}");
    }
}
