// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound that comes from far away and meets a hard body: what it throws back,
//! and the pressure the two make together. The body sends out what would stop
//! the wave on its skin. Design: `docs/design/sound.md`, "Sound from outside".

use super::equation::pressures;
use super::outside::Radiator;
use super::skin::{Around, Skin};
use crate::{Medium, SoundError};
use kangal_field::vec3::{dot, norm, sub, V3};
use kangal_linsolve::c64;
use std::f64::consts::{PI, TAU};

/// A plane wave, whose phase is that at the middle of the skin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    /// The way it runs, of length one.
    pub way: V3,
    pub pressure: c64,
}

/// Waves from this many ways are as good as sound from all sides, at least.
const LEAST: f64 = 60.0;

/// So many waves stand for a sound from all sides on a skin of `radius`.
pub fn waves_needed(radius: f64, frequency: f64, medium: &Medium) -> usize {
    let size = TAU * frequency / medium.speed * 2.0 * radius;
    (2.0 * size * size).max(LEAST).ceil() as usize
}

/// `count` waves spread evenly over all ways. Their phases have nothing to do
/// with each other: their energies add up, to that of one of `pressure`.
pub fn from_all(count: usize, pressure: f64) -> Vec<Wave> {
    let turn = PI * (1.0 + 5f64.sqrt());
    let own = c64::new(pressure / (count as f64).sqrt(), 0.0);
    let of = |i: usize| {
        let at = i as f64 + 0.5;
        let up = 1.0 - 2.0 * at / count as f64;
        let flat = (1.0 - up * up).max(0.0).sqrt();
        let (sin, cos) = (turn * at).sin_cos();
        Wave {
            way: [flat * cos, flat * sin, up],
            pressure: own,
        }
    };
    (0..count).map(of).collect()
}

/// A hard body that stands still in the open, met by waves of one frequency.
#[derive(Clone, Debug)]
pub struct Thrown<'s> {
    skin: &'s Skin,
    medium: Medium,
    frequency: f64,
    waves: Vec<Wave>,
    /// What the body sends back, for each wave.
    back: Vec<Radiator<'s>>,
}

impl<'s> Thrown<'s> {
    pub fn of(
        skin: &'s Skin,
        medium: Medium,
        waves: &[Wave],
        frequency: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Thrown<'s>, SoundError> {
        if skin.around != Around::Free {
            return Err(SoundError::BadSkin("does not stand in the open"));
        }
        for w in waves {
            if (norm(w.way) - 1.0).abs() > 1e-6 || !w.pressure.is_finite() {
                return Err(SoundError::BadValue("a wave from outside".into()));
            }
        }
        medium.check()?;
        let k = TAU * frequency / medium.speed;
        let still = |w: &Wave| -> Vec<c64> {
            let of = |p: &super::Piece| {
                let into = dot(w.way, p.normal) / medium.impedance();
                -at(w, p.centre, skin.centre, k) * into
            };
            skin.pieces.iter().map(of).collect()
        };
        let velocities: Vec<Vec<c64>> = waves.iter().map(still).collect();
        let found = pressures(skin, &medium, &velocities, frequency, stopped)?;
        let back = velocities.into_iter().zip(found);
        let back = back.map(|(velocity, pressure)| Radiator {
            skin,
            medium,
            frequency,
            velocity,
            pressure,
        });
        Ok(Thrown {
            skin,
            medium,
            frequency,
            waves: waves.to_vec(),
            back: back.collect(),
        })
    }

    fn wave(&self) -> f64 {
        TAU * self.frequency / self.medium.speed
    }

    /// The size of the pressure on each piece of the skin: of one wave as it
    /// is, of several by their energies.
    pub fn on_skin(&self) -> Vec<f64> {
        let places: Vec<V3> = self.skin.pieces.iter().map(|p| p.centre).collect();
        let back = self.back.iter().map(|b| b.pressure.clone());
        self.together(&places, back)
    }

    /// The same at points outside.
    pub fn at(&self, points: &[V3]) -> Vec<f64> {
        self.together(points, self.back.iter().map(|b| b.at(points)))
    }

    fn together(&self, points: &[V3], back: impl Iterator<Item = Vec<c64>>) -> Vec<f64> {
        let k = self.wave();
        let mut sum = vec![0.0; points.len()];
        for (w, back) in self.waves.iter().zip(back) {
            for ((sum, x), p) in sum.iter_mut().zip(points).zip(back) {
                *sum += (at(w, *x, self.skin.centre, k) + p).norm_sqr();
            }
        }
        sum.into_iter().map(f64::sqrt).collect()
    }
}

/// The wave alone at `x`.
fn at(w: &Wave, x: V3, middle: V3, k: f64) -> c64 {
    w.pressure * c64::from_polar(1.0, -k * dot(w.way, sub(x, middle)))
}

#[cfg(test)]
#[path = "incoming_tests.rs"]
mod tests;
