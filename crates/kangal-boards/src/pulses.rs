// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts that are switched on and off (docs/design/boards.md, "Pulses"): the
//! equations of the steady board with the heat its layers and its parts store,
//! followed until one round is like the one before.

use crate::air::Surroundings;
use crate::board::Board;
use crate::cooling::{checked, settled, Cooled};
use crate::error::{bad, BoardError};
use kangal_field::{larger, largest};
use kangal_linsolve::{Analysis, Coo};

/// How a part runs: the power of its [`crate::Part`] is the mean.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulse {
    /// Switched on for so long, s, once in every so many s.
    pub on: f64,
    pub every: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pulsed {
    /// At the mean powers, but with the highest temperatures of every part.
    pub hottest: Cooled,
    /// The lowest temperatures of the junctions, K.
    pub lowest: Vec<f64>,
    /// The times of the last round, s, and the junctions over them, K.
    pub times: Vec<f64>,
    pub courses: Vec<Vec<f64>>,
}

/// Steps in the shortest time any part is on or off.
const STEPS: f64 = 10.0;
const MOST_STEPS: f64 = 5000.0;
/// It is followed until no highest temperature changes by more from round to
/// round, K.
const ALIKE: f64 = 0.1;
const ROUNDS: usize = 100;
/// J/(mm³·K) of copper: 8960 kg/m³ times 385 J/(kg·K).
const COPPER: f64 = 3.449_6e-3;

impl Pulse {
    /// The part of the time from `from` to `to` in which it is on.
    fn share(&self, from: f64, to: f64) -> f64 {
        // On for so long from the start of all until `t`.
        let run = |t: f64| {
            let rounds = (t / self.every).floor();
            rounds * self.on + (t - rounds * self.every).min(self.on)
        };
        (run(to) - run(from)) / (to - from)
    }
}

/// The temperatures of `board` whose parts run by `pulses`, all switched on
/// together at first; `None`: always on. `stores`: J/K of each part.
/// `laminate`: J/(mm³·K). The films are those of the mean powers.
pub fn pulse(
    board: &Board,
    surroundings: &Surroundings,
    pulses: &[Option<Pulse>],
    stores: &[f64],
    laminate: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Pulsed, BoardError> {
    let above = |v: f64| v > 0.0 && v.is_finite();
    let sound = |p: &Pulse| above(p.on) && above(p.every) && p.on < p.every;
    let own: Vec<Pulse> = pulses.iter().flatten().copied().collect();
    if own.is_empty() || !own.iter().all(sound) {
        return Err(bad("a part must be switched off for a while in each round"));
    }
    let fits = pulses.len() == board.parts.len() && stores.len() == board.parts.len();
    if !(fits && above(laminate) && stores.iter().all(|c| *c >= 0.0 && c.is_finite())) {
        return Err(bad("the heat that the parts and the board store"));
    }
    let round = largest(own.iter().map(|p| p.every));
    let whole = |p: &Pulse| {
        let times = round / p.every;
        (times - times.round()).abs() < 1e-6 * times
    };
    if !own.iter().all(whole) {
        return Err(bad(
            "the longest round of the pulses must be a whole number of rounds of each other part",
        ));
    }
    let short = own.iter().map(|p| p.on.min(p.every - p.on));
    let short = short.fold(f64::INFINITY, f64::min);
    let count = (STEPS * round / short).ceil();
    if count > MOST_STEPS {
        return Err(bad(
            "one part is switched so much faster than another that the two cannot be followed \
             together: give the fast one its mean power",
        ));
    }
    let step = round / count;
    let steps = count as usize;

    let net = checked(board, surroundings)?;
    let (mut t, rounds) = settled(&net, surroundings, stopped)?;
    let mut hottest = net.found(surroundings, &t, rounds);
    let unknowns = net.unknowns();
    let mut stored = vec![0.0; unknowns];
    let grid = &board.grid;
    for (s, slab) in board.sheet.slabs().iter().enumerate() {
        let shares = slab.layer.map(|l| board.shares(l));
        for &n in &net.cells {
            let copper = shares.as_ref().map_or(0.0, |f| f[n]);
            let own = copper * COPPER + (1.0 - copper) * laminate;
            if let Some(i) = net.at(s, n) {
                stored[i] = own * slab.thickness * grid.area();
            }
        }
    }
    for (p, c) in stores.iter().enumerate() {
        stored[net.of_part(p)[0]] = *c;
    }
    let mut lines = Coo::new(unknowns, unknowns);
    for &(a, b, g) in &net.fixed {
        lines.push(a, a, g);
        lines.push(b, b, g);
        lines.push(a, b, -g);
        lines.push(b, a, -g);
    }
    let mut still = vec![0.0; unknowns];
    for (i, g, at) in net.ways_out(surroundings, &t) {
        lines.push(i, i, g);
        still[i] += g * at;
    }
    // Two stages of one matrix, of the second order, and without swings where
    // nothing is stored (Alexander 1977).
    let gamma = 1.0 - 0.5f64.sqrt();
    let leads = lines.to_csr();
    let mut both = Coo::new(unknowns, unknowns);
    for (i, c) in stored.iter().enumerate() {
        both.push(i, i, c / (gamma * step));
        for k in leads.indptr[i]..leads.indptr[i + 1] {
            both.push(i, leads.indices[k] as usize, leads.vals[k]);
        }
    }
    let both = both.to_csr();
    let matrix = Analysis::of(&both)?.factor(&both, stopped)?;

    let heats = |i: usize| -> Vec<f64> {
        let [from, to] = [i, i + 1].map(|i| i as f64 * step);
        let mut out = still.clone();
        for (p, part) in board.parts.iter().enumerate() {
            // The mean power, all of it in the time it is on.
            let now = pulses[p].map_or(1.0, |u| u.share(from, to) * u.every / u.on);
            out[net.of_part(p)[0]] += part.power * now;
        }
        out
    };
    let heats: Vec<Vec<f64>> = (0..steps).map(heats).collect();
    let mut before: Option<Vec<f64>> = None;
    for _ in 0..ROUNDS {
        let mut out = Pulsed {
            lowest: vec![f64::INFINITY; board.parts.len()],
            courses: vec![Vec::with_capacity(steps + 1); board.parts.len()],
            ..Pulsed::default()
        };
        let mut highest = vec![[f64::NEG_INFINITY; 3]; board.parts.len()];
        let mut keep = |i: usize, t: &[f64]| {
            out.times.push(i as f64 * step);
            for (p, own) in net.parts(t).into_iter().enumerate() {
                let own = own.map(|v| v + surroundings.around);
                highest[p] = [0, 1, 2].map(|k| larger(highest[p][k], own[k]));
                out.lowest[p] = out.lowest[p].min(own[0]);
                out.courses[p].push(own[0]);
            }
        };
        keep(0, &t);
        for (i, heat) in heats.iter().enumerate() {
            if stopped() {
                return Err(BoardError::Stopped);
            }
            // Each stage: C (x - from) / (gamma step) = heat - K x.
            let stage = |from: &[f64]| {
                let own = from.iter().zip(&stored).zip(heat);
                let right: Vec<f64> = own.map(|((x, c), q)| q + c * x / (gamma * step)).collect();
                matrix.solve(&right)
            };
            let first = stage(&t)?;
            let on = (1.0 - gamma) / gamma;
            let from = t.iter().zip(&first).map(|(a, b)| a + on * (b - a));
            t = stage(&from.collect::<Vec<f64>>())?;
            keep(i + 1, &t);
        }
        let now: Vec<f64> = highest.iter().map(|h| h[0]).collect();
        if !now.iter().all(|v| v.is_finite()) {
            return Err(bad("the temperatures of the pulses are no numbers"));
        }
        let alike = before.as_ref().is_some_and(|b| {
            let mut pairs = b.iter().zip(&now);
            pairs.all(|(a, b)| (a - b).abs() < ALIKE)
        });
        if alike {
            for (own, [junction, case, under]) in hottest.parts.iter_mut().zip(highest) {
                own.junction = junction;
                own.case = case;
                own.board = under;
            }
            out.hottest = hottest;
            return Ok(out);
        }
        before = Some(now);
    }
    Err(bad(
        "the temperatures did not become alike from round to round: the board stores too much \
         heat for pulses this short, so give the parts their mean power",
    ))
}
