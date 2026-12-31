// SPDX-License-Identifier: AGPL-3.0-or-later
//! The loudness of a sound that changes: each critical band dies away slowly
//! after a sound has gone, the slower the longer it lasted, and the whole is
//! felt with a lag (E. Zwicker, J. Acoust. Soc. Am. 62 (1977) 675; ISO
//! 532-1:2017, the method for sounds that vary with time). Design:
//! `docs/design/heard-sound.md`, "Over time".

use super::bands::{levels_of_bands, BANDS, PER_SECOND};
use super::loudness::{core, phon, spread, Field, Loudness, HIGHEST, PLACES};
use super::Signal;
use crate::SoundError;

/// s: how fast a band dies away after a short sound, after a long one, and
/// how long a sound must last for that.
const SHORT: f64 = 0.005;
const LONG: f64 = 0.015;
const LASTS: f64 = 0.075;
/// Pieces of each step in which the bands die away.
const PIECES: usize = 24;
/// The two lags with which the whole is felt, s, and their shares.
const LAGS: [(f64, f64); 2] = [(0.0035, 0.47), (0.07, 0.53)];

/// The loudness from the beginning on, 500 times a second.
#[derive(Clone, Debug)]
pub struct Course {
    pub step: f64,
    /// In each band a third of an octave wide, dB.
    pub levels: Vec<[f64; BANDS]>,
    /// As felt, sone.
    pub sones: Vec<f64>,
    /// sone/Bark at the places of [`Loudness::specific`], before the lag.
    pub specific: Vec<Vec<f64>>,
    /// acum.
    pub sharpness: Vec<f64>,
}

pub fn over_time(
    sound: &Signal,
    field: Field,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Course, SoundError> {
    let levels = levels_of_bands(sound, stopped)?;
    if levels.iter().flatten().any(|l| *l > HIGHEST) {
        return Err(SoundError::BadValue(format!(
            "a loudness of more than {HIGHEST} dB in a band"
        )));
    }
    let mut dying = Dying::new();
    let felt = levels.iter().map(|l| spread(&dying.after(core(l, field))));
    let all: Vec<Loudness> = felt.collect();
    let mut lags = [0.0; 2];
    let keep = LAGS.map(|(lag, _)| (-1.0 / (PER_SECOND * lag)).exp());
    let lagging = |own: &Loudness| {
        let mut sum = 0.0;
        for ((lag, keep), (_, share)) in lags.iter_mut().zip(keep).zip(LAGS) {
            *lag = keep * *lag + (1.0 - keep) * own.sones;
            sum += share * *lag;
        }
        sum
    };
    Ok(Course {
        step: 1.0 / PER_SECOND,
        levels,
        sones: all.iter().map(lagging).collect(),
        sharpness: all.iter().map(Loudness::sharpness).collect(),
        specific: all.into_iter().map(|l| l.specific).collect(),
    })
}

/// What each band still feels. Like two vessels: the first fills at once and
/// empties by itself (`SHORT`), but slower as long as the second, which
/// fills through a narrow pipe (`LASTS`), stands as high; both together
/// empty with `LONG`.
struct Dying {
    first: [f64; 21],
    second: [f64; 21],
    before: [f64; 21],
    /// What one piece of time makes of the two.
    turns: [[f64; 2]; 2],
    together: f64,
    filling: f64,
}

impl Dying {
    fn new() -> Dying {
        let time = 1.0 / (PER_SECOND * PIECES as f64);
        // dx/dt = A x, over one piece by the first terms of its series: the
        // piece is 60 times shorter than the shortest time.
        let back = (LONG - SHORT) / (LASTS * SHORT);
        let a = [[-1.0 / SHORT - back, back], [1.0 / LASTS, -1.0 / LASTS]];
        let mut turns = [[1.0, 0.0], [0.0, 1.0]];
        let mut term = turns;
        for n in 1..=6 {
            let by = time / f64::from(n);
            let times = |i: usize, j: usize| by * (a[i][0] * term[0][j] + a[i][1] * term[1][j]);
            let next = [[times(0, 0), times(0, 1)], [times(1, 0), times(1, 1)]];
            term = next;
            for i in 0..2 {
                for j in 0..2 {
                    turns[i][j] += term[i][j];
                }
            }
        }
        Dying {
            first: [0.0; 21],
            second: [0.0; 21],
            before: [0.0; 21],
            turns,
            together: (-time / LONG).exp(),
            filling: (-time / LASTS).exp(),
        }
    }

    /// What is felt once the bands have gone from what they had to `now`.
    fn after(&mut self, now: [f64; 21]) -> [f64; 21] {
        for (band, now) in now.iter().enumerate() {
            let (mut x, mut y) = (self.first[band], self.second[band]);
            let before = self.before[band];
            for piece in 1..=PIECES {
                let comes = before + (now - before) * piece as f64 / PIECES as f64;
                let held = y;
                (x, y) = if x > y {
                    let [a, b] = self.turns;
                    let next = a[0] * x + a[1] * y;
                    (next, (b[0] * x + b[1] * y).min(next))
                } else {
                    (x * self.together, x * self.together)
                };
                if comes >= x {
                    x = comes;
                    y = (comes + (held - comes) * self.filling).min(comes);
                }
            }
            (self.first[band], self.second[band]) = (x, y);
        }
        self.before = now;
        self.first
    }
}

/// The value that `part` of all are above.
pub(super) fn above(values: impl IntoIterator<Item = f64>, part: f64) -> f64 {
    let mut all: Vec<f64> = values.into_iter().collect();
    if all.is_empty() {
        return 0.0;
    }
    all.sort_by(f64::total_cmp);
    let at = (1.0 - part) * (all.len() - 1) as f64;
    let (low, high) = (all[at as usize], all[(at.ceil()) as usize]);
    low + at.fract() * (high - low)
}

impl Course {
    /// The loudness that is reached or passed in 5 % of the time: what people
    /// say of the whole, sone.
    pub fn n5(&self) -> f64 {
        above(self.sones.iter().copied(), 0.05)
    }

    pub fn largest(&self) -> f64 {
        self.sones.iter().copied().fold(0.0, kangal_field::larger)
    }

    pub fn phon5(&self) -> f64 {
        phon(self.n5())
    }

    /// The mean loudness at each place, sone/Bark.
    pub fn mean_specific(&self) -> Vec<f64> {
        let mut out = vec![0.0; PLACES];
        for one in &self.specific {
            out.iter_mut().zip(one).for_each(|(o, v)| *o += v);
        }
        let count = self.specific.len().max(1) as f64;
        out.iter_mut().for_each(|o| *o /= count);
        out
    }

    /// The mean sharpness, each moment counted by its loudness, acum.
    pub fn mean_sharpness(&self) -> f64 {
        let whole: f64 = self.sones.iter().sum();
        if whole < 1e-9 {
            return 0.0;
        }
        let each = self.sharpness.iter().zip(&self.sones);
        each.map(|(s, n)| s * n).sum::<f64>() / whole
    }

    /// The loudness over the time.
    pub fn points(&self) -> impl Iterator<Item = [f64; 2]> + '_ {
        let of = |(i, n): (usize, &f64)| [i as f64 * self.step, *n];
        self.sones.iter().enumerate().map(of)
    }
}
