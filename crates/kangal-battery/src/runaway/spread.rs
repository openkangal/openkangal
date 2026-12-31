// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hot cells beside each other: each one temperature, heat between them and
//! to the surroundings.

use super::reactions::{Contents, Progress};
use crate::error::BatteryError;

/// W/(m² K⁴).
const RADIATES: f64 = 5.670_374e-8;
/// A cell counts as run away when half of its positive electrode has reacted
/// and it once heated itself by this, K/s, above [`HOT`], K: twenty degrees a
/// minute, as in the oven tests. The speed alone is not enough: the film can
/// give it for a moment, after which the cell cools again.
const RUNS: f64 = 20.0 / 60.0;
const HOT: f64 = 423.15;
const TURNED: f64 = 0.5;
/// No step warms a cell by more, K.
const WARMS: f64 = 0.5;
const MOST_STEPS: usize = 4_000_000;

/// The heat a cell sets free, and that between cells, may be this many times
/// larger or smaller: our judgement from how far published measurements of
/// alike cells lie apart, not a value of a standard.
pub const HEAT_DOUBT: f64 = 1.3;
pub const PATH_DOUBT: f64 = 1.3;

/// Between two cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Path {
    pub cells: [usize; 2],
    /// Between their surfaces, W/K.
    pub conducts: f64,
    /// Area times what each sees of the other and how black both are, m².
    pub radiates: f64,
}

/// Cells of one kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub count: usize,
    pub contents: Contents,
    /// J/K, and from the middle to the surface, K/W.
    pub heat_capacity: f64,
    pub inside: f64,
    pub paths: Vec<Path>,
    /// To the surroundings, of each cell: W/K, and m² times how black.
    pub film: f64,
    pub radiates: f64,
}

/// What makes them hot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Heating {
    /// The surroundings are hot from the start.
    Oven,
    /// One cell is heated with this power, W, until half of its positive
    /// electrode has reacted.
    One { cell: usize, power: f64 },
}

/// What became of one cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fate {
    /// s; `None`: it did not run away.
    pub ran_away: Option<f64>,
    /// K, and when, s.
    pub hottest: f64,
    pub at: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub fates: Vec<Fate>,
    /// s, and K of each cell.
    pub moments: Vec<(f64, Vec<f64>)>,
    /// J that came in or was made less what left and stayed, as a part of
    /// all of it.
    pub balance: f64,
}

impl Told {
    pub fn ran_away(&self) -> usize {
        self.fates.iter().filter(|f| f.ran_away.is_some()).count()
    }

    /// Did a cell run away that was not heated by hand?
    pub fn spreads(&self, heating: Heating) -> bool {
        let own = |(n, f): (usize, &Fate)| {
            f.ran_away.is_some() && !matches!(heating, Heating::One { cell, .. } if cell == n)
        };
        self.fates.iter().enumerate().any(own)
    }
}

impl Group {
    fn check(&self, start: f64, around: f64) -> Result<(), BatteryError> {
        let above = |v: f64| v.is_finite() && v > 0.0;
        let not_below = |v: f64| v.is_finite() && v >= 0.0;
        let c = &self.contents;
        let paths = self.paths.iter().all(|p| {
            let [a, b] = p.cells;
            a != b && a.max(b) < self.count && not_below(p.conducts) && not_below(p.radiates)
        });
        let sound = self.count > 0
            && [
                c.carbon,
                c.oxide,
                c.electrolyte,
                c.heats,
                self.heat_capacity,
                start,
                around,
            ]
            .into_iter()
            .all(above)
            && [self.inside, self.film, self.radiates]
                .into_iter()
                .all(not_below)
            && paths;
        match sound {
            true => Ok(()),
            false => BatteryError::input(
                "every cell needs a content and a heat capacity above zero, and no heat may flow \
                 by a number below zero",
            ),
        }
    }

    /// The same with `heats` times the heat set free, and `paths` times what
    /// passes from cell to cell.
    pub fn doubted(&self, heats: f64, paths: f64) -> Group {
        let mut out = self.clone();
        out.contents.heats *= heats;
        for p in &mut out.paths {
            p.conducts *= paths;
            p.radiates *= paths;
        }
        out
    }
}

/// The heat from `a` to `b`, both K in the middle of a cell or, without an
/// inner resistance, of what is around.
fn passes(a: f64, b: f64, conducts: f64, radiates: f64, inside: f64) -> (f64, f64) {
    let across = conducts + radiates * RADIATES * (a * a + b * b) * (a + b);
    let all = if across > 0.0 {
        1.0 / (inside + 1.0 / across)
    } else {
        0.0
    };
    (all * (a - b), all)
}

/// What goes into each cell, W, how much more leaves it for each K it is
/// warmer, and what all give to the surroundings.
struct Flows {
    into: Vec<f64>,
    holds: Vec<f64>,
    out: f64,
}

impl Flows {
    fn of(group: &Group, kelvin: &[f64], around: f64) -> Flows {
        let n = group.count;
        let (mut into, mut holds) = (vec![0.0; n], vec![0.0; n]);
        for p in &group.paths {
            let [a, b] = p.cells;
            let inside = 2.0 * group.inside;
            let across = passes(kelvin[a], kelvin[b], p.conducts, p.radiates, inside);
            into[a] -= across.0;
            into[b] += across.0;
            holds[a] += across.1;
            holds[b] += across.1;
        }
        let mut out = 0.0;
        for c in 0..n {
            let across = passes(kelvin[c], around, group.film, group.radiates, group.inside);
            into[c] -= across.0;
            holds[c] += across.1;
            out += across.0;
        }
        Flows { into, holds, out }
    }
}

/// `group`, at `start` K at first in surroundings at `around` K, for `time`.
/// About `kept` moments are given back.
pub fn heat(
    group: &Group,
    heating: Heating,
    [start, around]: [f64; 2],
    time: f64,
    kept: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Told, BatteryError> {
    group.check(start, around)?;
    let n = group.count;
    let sound = match heating {
        Heating::Oven => true,
        Heating::One { cell, power } => cell < n && power > 0.0 && power.is_finite(),
    };
    if !sound || !(time > 0.0 && time.is_finite()) {
        return BatteryError::input("a cell to heat, a power and a time above zero are needed");
    }
    let mut kelvin = vec![start; n];
    let mut progress = vec![Progress::default(); n];
    let mut fast = vec![false; n];
    let mut fates = vec![
        Fate {
            ran_away: None,
            hottest: start,
            at: 0.0,
        };
        n
    ];
    let every = time / kept.max(2) as f64;
    let mut moments = vec![(0.0, kelvin.clone())];
    let mut now = 0.0;
    let (mut came, mut made, mut went) = (0.0, 0.0, 0.0);
    for count in 0.. {
        if count > MOST_STEPS {
            return Err(BatteryError::NotSolved(format!(
                "the reactions need too many steps: only {now:.0} s were reached"
            )));
        }
        if count % 64 == 0 && stopped() {
            return Err(BatteryError::Stopped);
        }
        let mut heater = vec![0.0; n];
        if let Heating::One { cell, power } = heating {
            if progress[cell].oxide < TURNED {
                heater[cell] = power;
            }
        }
        let first = Flows::of(group, &kelvin, around);
        let own: Vec<f64> = (progress.iter().zip(&kelvin))
            .map(|(p, t)| p.power(&group.contents, *t))
            .collect();
        // As fast as the fastest cell needs, and no longer than heat needs
        // to go from cell to cell.
        let mut step = (time - now).min(every);
        for c in 0..n {
            let speed = (own[c] + heater[c] + first.into[c]).abs().max(own[c]);
            step = step.min(WARMS * group.heat_capacity / speed.max(1e-12));
            step = step.min(0.1 * group.heat_capacity / first.holds[c].max(1e-12));
        }
        // All goes on as it is in the middle of the step.
        let half: Vec<f64> = (0..n)
            .map(|c| {
                let all = own[c] + heater[c] + first.into[c];
                kelvin[c] + 0.5 * step * all / group.heat_capacity
            })
            .collect();
        let flows = Flows::of(group, &half, around);
        for c in 0..n {
            let free = progress[c].pass(&group.contents, half[c], step);
            kelvin[c] += (free + step * (heater[c] + flows.into[c])) / group.heat_capacity;
            made += free;
            let f = &mut fates[c];
            if kelvin[c] > f.hottest {
                (f.hottest, f.at) = (kelvin[c], now + step);
            }
            fast[c] |= kelvin[c] > HOT && free > RUNS * step * group.heat_capacity;
            if f.ran_away.is_none() && fast[c] && progress[c].oxide > TURNED {
                f.ran_away = Some(now + step);
            }
        }
        came += heater.iter().sum::<f64>() * step;
        went += flows.out * step;
        now += step;
        let done = now >= time * (1.0 - 1e-12);
        let last = moments.last().map_or(0.0, |m| m.0);
        // Moments in between where it goes fast.
        let jump = moments.last().map_or(0.0, |m| {
            let each = m.1.iter().zip(&kelvin).map(|(a, b)| (a - b).abs());
            each.fold(0.0, kangal_field::larger)
        });
        if done || now - last >= 0.999 * every || jump > 25.0 {
            moments.push((now, kelvin.clone()));
        }
        if done {
            break;
        }
    }
    let stays: f64 = kelvin
        .iter()
        .map(|t| group.heat_capacity * (t - start))
        .sum();
    let all = (came + made).abs().max(went.abs()).max(stays.abs());
    Ok(Told {
        fates,
        moments,
        balance: (came + made - went - stays) / all.max(1e-9),
    })
}

/// How many times less heat may go from cell to cell at most for the fire
/// to stay in the first cell: 1 when it does so already, `None` when even
/// two hundred times less is too much. By trying, for a pessimist: with
/// [`HEAT_DOUBT`] times the heat.
pub fn stops_at(
    group: &Group,
    heating: Heating,
    temperatures: [f64; 2],
    time: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Option<f64>, BatteryError> {
    let spreads = |times: f64| {
        let own = group.doubted(HEAT_DOUBT, times);
        let told = heat(&own, heating, temperatures, time, 2, stopped)?;
        Ok::<bool, BatteryError>(told.spreads(heating))
    };
    if !spreads(1.0)? {
        return Ok(Some(1.0));
    }
    let (mut stops, mut goes) = (0.005, 1.0);
    if spreads(stops)? {
        return Ok(None);
    }
    for _ in 0..7 {
        let middle = f64::sqrt(stops * goes);
        if spreads(middle)? {
            goes = middle;
        } else {
            stops = middle;
        }
    }
    Ok(Some(stops))
}
