// SPDX-License-Identifier: AGPL-3.0-or-later
//! The power of a machine from microphones around it, and what a day beside
//! it does to the ear. Design: `docs/design/heard-sound.md`, "Power" and "Dose".

use super::Judged;
use crate::levels::together;
use crate::SoundError;

/// How far the silent room must be below the machine, dB.
const APART: f64 = 6.0;
/// ρc for which 20 µPa on 1 m² are 1 pW, kg/(m² s).
const EVEN: f64 = 400.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Power {
    /// The mean level at the microphones, dB.
    pub mean: f64,
    /// Taken off for the noise of the silent room and for what the walls
    /// send back, dB.
    pub silent: f64,
    pub walls: f64,
    /// The level of the power, dB re 1 pW.
    pub level: f64,
    /// The room is too loud: the power is at most this.
    pub is_at_most: bool,
}

/// Around the machine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Around {
    /// The surface the microphones stand on with even shares, m².
    pub surface: f64,
    /// The level there while the machine stands, dB; absent: silence.
    pub silent: Option<f64>,
    /// What the walls swallow, m² of an open window; absent: no walls.
    pub swallowed: Option<f64>,
    /// Density times speed of sound of the air, kg/(m² s).
    pub impedance: f64,
}

/// `levels`: at each microphone, dB.
pub fn power(levels: &[f64], around: &Around) -> Result<Power, SoundError> {
    let above_zero = |v: f64| v > 0.0 && v.is_finite();
    let bad = |what: &str| Err(SoundError::BadValue(what.into()));
    if levels.is_empty() || !levels.iter().all(|l| l.is_finite()) {
        return bad("the levels of the microphones");
    }
    if !above_zero(around.surface) || !above_zero(around.impedance) {
        return bad("the surface around a machine or the air on it");
    }
    if !around.swallowed.is_none_or(above_zero) {
        return bad("a room that swallows no sound");
    }
    let mean = together(levels.iter().copied()) - 10.0 * (levels.len() as f64).log10();
    let apart = around.silent.map_or(f64::INFINITY, |l| mean - l);
    let is_at_most = apart < APART;
    let silent = -10.0 * (1.0 - 10f64.powf(-0.1 * apart.max(APART))).log10();
    let even = around.swallowed.map_or(0.0, |a| 4.0 * around.surface / a);
    let walls = 10.0 * (1.0 + even).log10();
    let air = 10.0 * (EVEN / around.impedance).log10();
    Ok(Power {
        mean,
        silent,
        walls,
        level: mean - silent - walls + 10.0 * around.surface.log10() + air,
        is_at_most,
    })
}

/// The part of the noise a day may bring, %, from `parts`: hours and dB(A).
/// `limit` dB(A) may last 8 hours, and half as long for each `step` dB more.
pub fn dose(parts: &[[f64; 2]], limit: f64, step: f64) -> f64 {
    let of = |[hours, level]: &[f64; 2]| hours * 2f64.powf((level - limit) / step) / 8.0;
    100.0 * parts.iter().map(of).sum::<f64>()
}

/// The steady level that brings the same `dose` in 8 hours, dB(A). With a
/// step of 3 dB as it is always written, with 10 instead of 9.97.
pub fn day_level(dose: f64, limit: f64, step: f64) -> f64 {
    let by = match step == 3.0 {
        true => 10.0,
        false => step / 2f64.log10(),
    };
    limit + by * (dose / 100.0).log10()
}

/// How much a sound bothers, as one number (E. Zwicker and H. Fastl), from
/// the loudness passed in 5 % of the time (sone), sharpness (acum), roughness
/// (asper) and fluctuation (vacil).
pub fn bother(loudness: f64, sharpness: f64, roughness: f64, fluctuation: f64) -> f64 {
    if !(loudness > 0.0) {
        return 0.0;
    }
    let sharp = 0.25 * (sharpness - 1.75).max(0.0) * (loudness + 10.0).log10();
    let swings = 2.18 / loudness.powf(0.4) * (0.4 * fluctuation + 0.6 * roughness);
    loudness * (1.0 + sharp.hypot(swings))
}

impl Judged {
    /// [`bother`] of the whole.
    pub fn bother(&self) -> f64 {
        bother(
            self.course.n5(),
            self.course.mean_sharpness(),
            self.roughness.mean,
            self.unevenness.fluctuation,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_microphones_on_half_a_ball() {
        let levels = [70.0, 71.0, 72.0, 73.0, 70.0, 71.0, 72.0, 73.0, 74.0, 69.0];
        let around = Around {
            surface: std::f64::consts::TAU * 2.25,
            silent: Some(61.0),
            swallowed: Some(200.0),
            impedance: 400.0,
        };
        let own = power(&levels, &around).unwrap();
        let known = [71.7564, 0.3811, 1.0814, 81.7975];
        for (got, known) in [own.mean, own.silent, own.walls, own.level]
            .iter()
            .zip(known)
        {
            assert!((got - known).abs() < 1e-4, "{got} {known}");
        }
        assert!(!own.is_at_most);
        let loud = Around {
            silent: Some(70.0),
            ..around
        };
        let own = power(&levels, &loud).unwrap();
        assert!(
            own.is_at_most && (own.silent - 1.2563).abs() < 1e-4,
            "{own:?}"
        );
        let free = Around {
            silent: None,
            swallowed: None,
            ..around
        };
        let own = power(&levels, &free).unwrap();
        assert_eq!([own.silent, own.walls], [0.0, 0.0]);
        assert!(power(&[], &free).is_err());
    }

    #[test]
    fn a_day_in_three_places() {
        let own = dose(&[[2.0, 91.0], [4.0, 88.0], [2.0, 80.0]], 85.0, 3.0);
        assert!((own - 207.8745).abs() < 1e-3, "{own}");
        assert!((day_level(own, 85.0, 3.0) - 88.1780).abs() < 1e-3);
        // 90 dB(A) and 5 dB: twice as much is 5 dB more.
        assert!((day_level(200.0, 90.0, 5.0) - 95.0).abs() < 1e-12);
    }

    #[test]
    fn bother_grows_with_all_four() {
        assert!((bother(20.0, 2.5, 0.5, 0.2) - 27.4612).abs() < 1e-3);
        assert_eq!(bother(20.0, 1.0, 0.0, 0.0), 20.0);
    }
}
