// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a turning machine sounds like for each turn: orders over the speed.
//! The sound is read at even steps of the angle, which marks of the shaft or
//! a table of the speed give. Design: `docs/design/heard-sound.md`, "Orders".

use super::fourier::of_real;
use super::Signal;
use crate::SoundError;
use std::f64::consts::TAU;

/// Turns of one piece; from one to the next is half of it. Orders are told
/// apart by one over this.
const TURNS: usize = 32;
/// Least values a turn.
const LEAST: usize = 64;
/// The highest order that can be asked for.
pub const MOST_ORDER: f64 = 200.0;
/// The time from one mark to the next may change by so much.
const JUMP: f64 = 0.3;
/// Marks made of a table of the speed, a turn.
const MADE: f64 = 8.0;
/// So many values for each period of the highest sound that is read.
const DENSE: f64 = 5.0;
/// Room before and behind a piece, s.
const ROOM: f64 = 0.02;

/// Where the shaft is: moments of its marks.
#[derive(Clone, Debug, PartialEq)]
pub struct Marks {
    /// s, rising.
    pub times: Vec<f64>,
    /// Marks a turn.
    pub per_turn: f64,
}

impl Marks {
    /// Of a channel with a pulse at each mark: where it rises through the
    /// middle of its swing, after it was in the lowest 30 % of it.
    pub fn of_pulses(channel: &Signal, per_turn: u32) -> Result<Marks, SoundError> {
        channel.check()?;
        let all = || channel.values.iter().copied();
        let low = all().fold(f64::INFINITY, f64::min);
        let high = all().fold(f64::NEG_INFINITY, f64::max);
        let level = |part: f64| low + part * (high - low);
        let mut is_armed = false;
        let mut times = Vec::new();
        for (i, w) in channel.values.windows(2).enumerate() {
            is_armed |= w[0] < level(0.3);
            if is_armed && w[0] < level(0.5) && w[1] >= level(0.5) {
                let part = (level(0.5) - w[0]) / (w[1] - w[0]);
                times.push((i as f64 + part) / channel.rate);
                is_armed = false;
            }
        }
        if times.len() < 3 || per_turn == 0 {
            return Err(SoundError::BadValue(
                "a channel of pulses with fewer than three pulses".into(),
            ));
        }
        Ok(Marks {
            times,
            per_turn: per_turn.into(),
        })
    }

    /// Of a table: s and turns a minute, straight between its points.
    pub fn of_speed(table: &[[f64; 2]]) -> Result<Marks, SoundError> {
        let rises = table.windows(2).all(|w| w[0][0] < w[1][0]);
        let turns = table.iter().all(|p| p[1] > 0.0 && p[1].is_finite());
        if table.len() < 2 || !rises || !turns {
            return Err(SoundError::BadValue(
                "a table of the speed whose times do not rise or that has no speed".into(),
            ));
        }
        let mut times = Vec::new();
        // Marks passed before the piece of the table.
        let mut before = 0.0;
        for w in table.windows(2) {
            let ([t0, n0], [t1, n1]) = (w[0], w[1]);
            let long = t1 - t0;
            let [n0, n1] = [n0, n1].map(|n| n * MADE / 60.0);
            let slope = (n1 - n0) / long;
            let behind = before + 0.5 * (n0 + n1) * long;
            while (times.len() as f64) < behind {
                let left = times.len() as f64 - before;
                let root = (n0 * n0 + 2.0 * slope * left).max(0.0).sqrt();
                times.push(t0 + 2.0 * left / (n0 + root));
            }
            before = behind;
        }
        if times.len() < 3 {
            return Err(SoundError::BadValue("a speed for less than a turn".into()));
        }
        Ok(Marks {
            times,
            per_turn: MADE,
        })
    }

    /// Runs of marks, from one to another, whose distances change little.
    fn runs(&self) -> Vec<[usize; 2]> {
        let mut out = Vec::new();
        let mut first = 0;
        for (i, w) in self.times.windows(3).enumerate() {
            let change = (w[2] - w[1]) / (w[1] - w[0]);
            if !(1.0 - JUMP..=1.0 / (1.0 - JUMP)).contains(&change) {
                out.push([first, i + 1]);
                first = i + 1;
            }
        }
        out.push([first, self.times.len() - 1]);
        out.retain(|[a, b]| b - a >= 2);
        out
    }

    /// When mark `q` passes, whole or not: a parabola through the three
    /// marks around it, all of the run `run`.
    fn time(&self, q: f64, run: [usize; 2]) -> f64 {
        let m = (q.round() as usize).clamp(run[0] + 1, run[1] - 1);
        let [a, b, c] = [m - 1, m, m + 1].map(|i| self.times[i]);
        let (h1, h2) = (a - b, c - b);
        let curved = (1.0 / h2 + 1.0 / h1) / (h2 - h1);
        let speed = (1.0 - curved * h2 * h2) / h2;
        let q = q - m as f64;
        let root = (speed * speed + 4.0 * curved * q).max(0.0).sqrt();
        b + 2.0 * q / (speed + root)
    }
}

/// The orders at one speed.
#[derive(Clone, Debug, PartialEq)]
pub struct AtSpeed {
    /// The middle of the piece, s.
    pub time: f64,
    /// Turns a minute.
    pub speed: f64,
    /// Peak values, Pa, at each `Orders::line`.
    pub sizes: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Orders {
    /// From one order to the next that is told apart.
    pub line: f64,
    pub pieces: Vec<AtSpeed>,
    /// So often the speed jumped: there is nothing across a jump.
    pub jumps: usize,
}

/// A value between the even ones: a curve of the third order through four.
fn between(values: &[f64], at: f64) -> f64 {
    if values.len() < 4 {
        return 0.0;
    }
    let i = (at.floor().max(1.0) as usize).min(values.len() - 3);
    let u = at - i as f64;
    let [a, b, c, d] = [i - 1, i, i + 1, i + 2].map(|i| values[i]);
    -u * (u - 1.0) * (u - 2.0) / 6.0 * a + (u + 1.0) * (u - 1.0) * (u - 2.0) / 2.0 * b
        - (u + 1.0) * u * (u - 2.0) / 2.0 * c
        + (u + 1.0) * u * (u - 1.0) / 6.0 * d
}

/// The orders of `sound` up to `highest`.
pub fn orders(
    sound: &Signal,
    marks: &Marks,
    highest: f64,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Orders, SoundError> {
    sound.check()?;
    if !(highest >= 1.0 && highest <= MOST_ORDER) {
        return Err(SoundError::BadValue(format!(
            "a highest order of {highest}"
        )));
    }
    let a_turn = ((4.0 * highest).ceil() as usize)
        .next_power_of_two()
        .max(LEAST);
    let runs = marks.runs();
    let mut out = Orders {
        line: 1.0 / TURNS as f64,
        pieces: Vec::new(),
        jumps: runs.len().saturating_sub(1),
    };
    let long = TURNS as f64 * marks.per_turn;
    for run in runs {
        let mut first = run[0] as f64;
        while first + long <= run[1] as f64 {
            if stopped() {
                return Err(SoundError::Stopped);
            }
            let count = TURNS * a_turn;
            let mark = |i: usize| first + i as f64 * marks.per_turn / a_turn as f64;
            let times: Vec<f64> = (0..=count).map(|i| marks.time(mark(i), run)).collect();
            if times[0] >= 0.0 && times[count] <= sound.length() {
                out.pieces.push(piece(sound, &times, a_turn, highest)?);
            }
            first += 0.5 * long;
        }
    }
    if out.pieces.is_empty() {
        return Err(SoundError::BadValue(format!(
            "a sound with fewer than {TURNS} turns at a speed without jumps"
        )));
    }
    Ok(out)
}

fn piece(
    sound: &Signal,
    times: &[f64],
    a_turn: usize,
    highest: f64,
) -> Result<AtSpeed, SoundError> {
    let count = times.len() - 1;
    let (from, to) = (times[0], times[count]);
    let turns = times
        .windows(2)
        .map(|w| 1.0 / (w[1] - w[0]) / a_turn as f64);
    let (least, most) = turns.fold((f64::INFINITY, 0.0), |(low, high): (f64, f64), n| {
        (low.min(n), kangal_field::larger(high, n))
    });
    if highest * most > 0.5 * sound.rate {
        return Err(SoundError::BadValue(format!(
            "order {highest} at {:.0} turns a minute, which is above {:.0} Hz, the highest sound \
             in this recording,",
            60.0 * most,
            0.5 * sound.rate
        )));
    }
    // What comes faster than the steps of the angle can tell goes first.
    let high = (0.4 * a_turn as f64 * least).max(1.2 * highest * most);
    let begin = ((from - ROOM).max(0.0) * sound.rate) as usize;
    let end = (((to + ROOM) * sound.rate).ceil() as usize + 1).min(sound.values.len());
    let mut own = Signal {
        rate: sound.rate,
        values: sound.values[begin..end].to_vec(),
    };
    if high < 0.5 * own.rate {
        own = own.below(high);
    }
    while own.rate < DENSE * high.min(0.5 * sound.rate) {
        own = own.doubled();
    }
    let start = begin as f64 / sound.rate;
    let window = |i: usize| 0.5 - 0.5 * (TAU * i as f64 / count as f64).cos();
    let at = |(i, t): (usize, &f64)| window(i) * between(&own.values, (t - start) * own.rate);
    let values: Vec<f64> = times[..count].iter().enumerate().map(at).collect();
    let lines = of_real(&values, count);
    let last = (highest * TURNS as f64).round() as usize;
    // The window adds up to half its length.
    let size = |k: usize| 4.0 * lines[k].norm() / count as f64;
    Ok(AtSpeed {
        time: 0.5 * (from + to),
        speed: 60.0 * TURNS as f64 / (to - from),
        sizes: (0..=last).map(size).collect(),
    })
}

impl Orders {
    /// The size of `order` in each piece: the largest of its line and the two
    /// beside it.
    pub fn over_speed(&self, order: f64) -> Vec<[f64; 2]> {
        let k = (order / self.line).round() as usize;
        let of = |p: &AtSpeed| {
            let last = p.sizes.len() - 1;
            let own = &p.sizes[k.saturating_sub(1).min(last)..=(k + 1).min(last)];
            [p.speed, kangal_field::largest(own.iter().copied())]
        };
        self.pieces.iter().map(of).collect()
    }

    /// The orders with the most energy over all speeds, the strongest first:
    /// peaks a quarter of an order apart at least.
    pub fn strongest(&self, most: usize) -> Vec<f64> {
        let count = self.pieces.first().map_or(0, |p| p.sizes.len());
        let energy = |k: usize| self.pieces.iter().map(|p| p.sizes[k].powi(2)).sum::<f64>();
        let all: Vec<f64> = (0..count).map(energy).collect();
        let is_peak = |k: &usize| all[*k] > all[k - 1] && all[*k] >= all[k + 1] && all[*k] > 0.0;
        let mut peaks: Vec<usize> = (2..count.saturating_sub(1)).filter(is_peak).collect();
        peaks.sort_by(|a, b| all[*b].total_cmp(&all[*a]));
        let mut out: Vec<f64> = Vec::new();
        for k in peaks {
            let order = k as f64 * self.line;
            if out.len() < most && out.iter().all(|o| (o - order).abs() >= 0.25) {
                out.push(order);
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "orders_tests.rs"]
mod tests;
