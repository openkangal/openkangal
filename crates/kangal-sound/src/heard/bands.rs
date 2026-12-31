// SPDX-License-Identifier: AGPL-3.0-or-later
//! The levels in bands a third of an octave wide as they change with time.
//! Design: `docs/design/heard-sound.md`, "Bands".

use super::fourier::{of_real, transform};
use super::signal::{level_of, Signal};
use crate::SoundError;
use kangal_linsolve::{c64, in_parallel};
use std::sync::Mutex;

/// 25 Hz to 12.5 kHz.
pub const BANDS: usize = 28;
/// The middles as they are called, Hz.
pub const MIDDLES: [f64; BANDS] = [
    25.0, 31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0,
    630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0, 8000.0,
    10_000.0, 12_500.0,
];
/// Values a second.
pub(super) const PER_SECOND: f64 = 500.0;
/// A filter of this order passes so much more noise than its band is wide
/// (`x / sin x` with x = pi/6), which is made up for.
const WIDER: f64 = std::f64::consts::FRAC_PI_3;

fn middle(band: usize) -> f64 {
    1000.0 * 10f64.powf(0.1 * (band as f64 - 16.0))
}

/// For each step of 2 ms the level in each band, dB.
///
/// A band is cut out of the whole spectrum with the slopes of a filter of the
/// third order (Butterworth); without the negative frequencies its transform
/// back is the wave with its envelope, so the energy needs little smoothing:
/// three times `2 / (3 f)`, `f` the middle or 1 kHz.
pub fn levels_of_bands(
    sound: &Signal,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<[f64; BANDS]>, SoundError> {
    sound.check()?;
    let own = sound.values.len();
    let length = (own + (0.25 * sound.rate) as usize).next_power_of_two();
    let whole = of_real(&sound.values, length);
    let steps = ((sound.length() * PER_SECOND) as usize).max(1);
    let out = Mutex::new(vec![[level_of(0.0); BANDS]; steps]);
    let step = |i: usize| ((i as f64 * sound.rate / PER_SECOND) as usize).min(own - 1);
    in_parallel((0..BANDS).collect(), |band| {
        let at = middle(band);
        // What cannot be in so few values stays silent.
        if stopped() || at > 0.5 * sound.rate {
            return;
        }
        let slope = WIDER / (10f64.powf(0.05) - 10f64.powf(-0.05));
        let mut x = vec![c64::default(); length];
        for (k, (x, whole)) in x
            .iter_mut()
            .zip(&whole)
            .enumerate()
            .take(length / 2)
            .skip(1)
        {
            let f = k as f64 * sound.rate / length as f64;
            let off = (f / at - at / f) * slope;
            *x = *whole * (2.0 / (1.0 + off.powi(6)).sqrt());
        }
        transform(&mut x, true);
        let keep = (-3.0 * at.min(1000.0) / (2.0 * sound.rate)).exp();
        let mut lag = [0.0; 3];
        let mut levels = Vec::with_capacity(steps);
        for (i, x) in x[..own].iter().enumerate() {
            let mut v = 0.5 * x.norm_sqr();
            for l in &mut lag {
                *l = keep * *l + (1.0 - keep) * v;
                v = *l;
            }
            while levels.len() < steps && step(levels.len()) == i {
                levels.push(level_of(v.sqrt()));
            }
        }
        let mut out = out.lock().expect("no band panics");
        out.iter_mut().zip(levels).for_each(|(o, l)| o[band] = l);
    });
    if stopped() {
        return Err(SoundError::Stopped);
    }
    Ok(out.into_inner().expect("no band panics"))
}
