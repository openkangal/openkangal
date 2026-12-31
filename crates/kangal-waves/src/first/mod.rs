// SPDX-License-Identifier: AGPL-3.0-or-later
//! First sizes of antennas from the frequency and one or two wishes. They are
//! where a study begins, not its answer: a patch is 2 to 5 % off in frequency,
//! a horn half a dB in gain. mm, Hz, ohm. Design: `docs/design/waves.md`,
//! "Ready antennas".

mod outline;
#[cfg(test)]
mod tests;

pub use outline::{Drawn, Lies, Piece, Role};

use crate::lines::Microstrip;
use crate::LIGHT;
use std::f64::consts::{PI, TAU};

/// The half-wave dipole: over the wave length, a little shorter than half of
/// it because its ends are thick.
const DIPOLE: f64 = 0.475;

/// What is wanted of an antenna.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Two rods of half a wave together, fed in the middle.
    Dipole,
    /// A rectangle of metal on a board over a plane, fed through the board
    /// where it has this resistance.
    Patch {
        permittivity: f64,
        /// Of the board.
        height: f64,
        resistance: f64,
    },
    /// A guide, wide along X and high along Y, that opens to both sides.
    /// `gain`: times that of an antenna that sends evenly everywhere.
    Horn { gain: f64, guide: [f64; 2] },
    /// Rods in a row with one that is fed.
    Row(RowLength),
    /// A ring far smaller than the wave; `around`: its length over that of
    /// the wave.
    Loop { around: f64 },
}

/// The rows whose rods were found by measuring (P. P. Viezbicke, NBS
/// Technical Note 688, 1976, table 1), by their length in waves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowLength {
    /// 0.4, 3 rods, 7.1 dB over a dipole.
    Three,
    /// 0.8, 5 rods, 9.2 dB.
    Five,
    /// 1.2, 6 rods, 10.2 dB.
    Six,
    /// 2.2, 12 rods, 12.25 dB.
    Twelve,
}

/// The first sizes.
#[derive(Clone, Debug, PartialEq)]
pub enum First {
    Dipole {
        length: f64,
    },
    Patch {
        /// Along the edges that send, and from one to the other.
        width: f64,
        length: f64,
        /// From the middle of such an edge to where it is fed.
        feed: f64,
        /// At the edge.
        resistance: f64,
        height: f64,
    },
    Horn {
        /// Of the opening, along X and Y.
        opening: [f64; 2],
        /// From the guide to the opening.
        depth: f64,
        guide: [f64; 2],
        /// The wave in the guide.
        wave: f64,
    },
    Row {
        /// Places and lengths; the second one is fed.
        rods: Vec<[f64; 2]>,
        thick: f64,
        /// dB over an antenna that sends evenly everywhere.
        gain: f64,
    },
    Loop {
        diameter: f64,
        /// With the losses left out.
        resistance: f64,
    },
}

/// `∫ sin t / t` from 0 to `x`.
fn sine_integral(x: f64) -> f64 {
    let steps = 2 * (8.0 * x.abs()).ceil().max(8.0) as usize;
    let of = |t: f64| if t == 0.0 { 1.0 } else { t.sin() / t };
    let h = x / steps as f64;
    let inner = (1..steps).map(|i| of(h * i as f64) * if i % 2 == 1 { 4.0 } else { 2.0 });
    h / 3.0 * (of(0.0) + of(x) + inner.sum::<f64>())
}

/// N. K. Nikolova after C. A. Balanis, Antenna Theory, chapter 14.
fn patch(wave: f64, frequency: f64, e: f64, h: f64, wanted: f64) -> Option<First> {
    let width = 0.5 * wave * (2.0 / (e + 1.0)).sqrt();
    let strip = Microstrip {
        width,
        height: h,
        thickness: 0.0,
        permittivity: e,
        loss_tangent: 0.0,
        resistivity: 0.0,
    };
    let effective = strip.resting_permittivity()?;
    let u = width / h;
    let longer = 0.412 * h * (effective + 0.3) * (u + 0.264) / ((effective - 0.258) * (u + 0.8));
    let length = 0.5 * wave / effective.sqrt() - 2.0 * longer;
    let x = TAU * frequency / LIGHT * width;
    let sum = -2.0 + x.cos() + x * sine_integral(x) + x.sin() / x;
    let resistance = 60.0 * PI * PI / sum;
    if !(length > 0.0 && wanted > 0.0 && wanted <= resistance) {
        return None;
    }
    Some(First::Patch {
        width,
        length,
        feed: length / PI * (wanted / resistance).sqrt().acos(),
        resistance,
        height: h,
    })
}

/// The horn with the most gain for its size (Balanis, chapter 13), made so
/// that both flares begin at the same place.
fn horn(wave: f64, frequency: f64, gain: f64, [a, b]: [f64; 2]) -> Option<First> {
    let k = TAU * frequency / LIGHT;
    let along = k * k - (PI / a).powi(2);
    if !(along > 0.0 && b > 0.0 && b <= a) {
        return None;
    }
    let other = |wide: f64| 0.5 * (b + (b * b + 8.0 * wide * (wide - a) / 3.0).sqrt());
    let of = |wide: f64| 0.51 * 4.0 * PI * wide * other(wide) / (wave * wave);
    let (mut lo, mut hi) = (a, 1e3 * wave);
    if !(of(lo) < gain && gain < of(hi)) {
        return None;
    }
    for _ in 0..200 {
        let m = 0.5 * (lo + hi);
        match of(m) < gain {
            true => lo = m,
            false => hi = m,
        }
    }
    Some(First::Horn {
        opening: [lo, other(lo)],
        depth: lo * (lo - a) / (3.0 * wave),
        guide: [a, b],
        wave: TAU / along.sqrt(),
    })
}

fn row(wave: f64, which: RowLength) -> First {
    // The directors, how far apart, and the gain over a dipole.
    let (directors, step, gain): (&[f64], f64, f64) = match which {
        RowLength::Three => (&[0.424], 0.2, 7.1),
        RowLength::Five => (&[0.428, 0.424, 0.428], 0.2, 9.2),
        RowLength::Six => (&[0.428, 0.420, 0.420, 0.428], 0.25, 10.2),
        RowLength::Twelve => (
            &[
                0.432, 0.415, 0.407, 0.398, 0.390, 0.390, 0.390, 0.390, 0.398, 0.407,
            ],
            0.2,
            12.25,
        ),
    };
    let ahead = (directors.iter().enumerate()).map(|(i, l)| [step * (i + 1) as f64, *l]);
    let rods = [[-0.2, 0.482], [0.0, DIPOLE]].into_iter().chain(ahead);
    First::Row {
        rods: rods.map(|r| r.map(|v| v * wave)).collect(),
        thick: 0.0085 * wave,
        gain: gain + 2.15,
    }
}

impl Kind {
    /// The first sizes at a frequency; `None` when there are none for these
    /// wishes.
    pub fn first(&self, frequency: f64) -> Option<First> {
        if !(frequency > 0.0 && frequency.is_finite()) {
            return None;
        }
        let wave = LIGHT / frequency;
        match *self {
            Kind::Dipole => Some(First::Dipole {
                length: DIPOLE * wave,
            }),
            Kind::Patch {
                permittivity,
                height,
                resistance,
            } => patch(wave, frequency, permittivity, height, resistance),
            Kind::Horn { gain, guide } => horn(wave, frequency, gain, guide),
            Kind::Row(which) => Some(row(wave, which)),
            // Longer ones do not have the same current all around.
            Kind::Loop { around } => (around > 0.0 && around <= 0.3).then(|| First::Loop {
                diameter: around * wave / PI,
                resistance: 20.0 * PI * PI * around.powi(4),
            }),
        }
    }
}
