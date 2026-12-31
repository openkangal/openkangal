// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pack under a load over time, until a cell is at its lowest voltage, at
//! an end of its charge, or the time is over.

use crate::circuit::{Answer, State};
use crate::cooling::Cooling;
use crate::error::BatteryError;
use crate::load::{Draw, Load};
use crate::pack::{Feed, Pack};
use crate::row::{share, Branch};
use crate::HOUR;

/// Most of the charge of a cell that goes in one step.
const CHARGE_STEP: f64 = 0.004;
/// The first step after a corner of the load, s, and how steps grow.
const FIRST: f64 = 0.5;
const GROWS: f64 = 1.4;
/// No step is longer, s.
const LONGEST_STEP: f64 = 60.0;
/// The end is found to this, s.
const SHARP: f64 = 0.01;
/// Cells times steps at most.
const MOST_WORK: usize = 400_000_000;

/// How the cells stand before the load: all alike and rested.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    pub charge: f64,
    /// K.
    pub kelvin: f64,
}

/// Why it ended; with the number of the cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The longest time was over.
    Time,
    /// A cell reached its lowest voltage, or its highest one in charging.
    Lowest(usize),
    Highest(usize),
    Empty(usize),
    Full(usize),
    /// The pack cannot give the power asked for, at any current.
    TooWeak,
}

/// The pack at one time.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    /// s.
    pub time: f64,
    /// Of the whole pack, A and V.
    pub current: f64,
    pub voltage: f64,
    /// Of each cell: charge, A, W of heat, K.
    pub cells: Vec<[f64; 4]>,
}

/// What came of a cell over the whole time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellSum {
    /// Ah that left it.
    pub given: f64,
    /// J of heat made in it.
    pub heat: f64,
    /// K, in its middle.
    pub hottest: f64,
    /// A, whichever way.
    pub most_current: f64,
    /// V.
    pub lowest: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub end: End,
    /// By time, the first at 0 s and the last at the end.
    pub moments: Vec<Moment>,
    pub cells: Vec<CellSum>,
    /// J the pack gave, and Ah.
    pub energy: f64,
    pub given: f64,
    /// J lost in what joins the cells.
    pub in_wiring: f64,
    /// J the coolant took.
    pub cooled: f64,
    /// What the cells gave less all that came of it, as a part of all that
    /// went in or out.
    pub balance: f64,
    /// The same of the heat made, taken away and kept.
    pub heat_balance: f64,
    /// K at the surface of the warmest cell at that time.
    pub warmest_surface: f64,
}

impl Outcome {
    /// s.
    pub fn time(&self) -> f64 {
        self.moments.last().map_or(0.0, |m| m.time)
    }

    /// The cell that got warmest, and how warm, K.
    pub fn warmest(&self) -> (usize, f64) {
        let all = self.cells.iter().map(|c| c.hottest).enumerate();
        all.fold((0, f64::NEG_INFINITY), |a, b| if b.1 > a.1 { b } else { a })
    }
}

/// The currents of a step.
struct Drawn {
    whole: f64,
    voltage: f64,
    cells: Vec<f64>,
}

struct Rows<'a> {
    pack: &'a Pack,
    branches: Vec<Branch>,
}

impl Rows<'_> {
    /// All rows at `current`.
    fn at(&self, current: f64) -> Drawn {
        let w = &self.pack.wiring;
        let mut out = Drawn {
            whole: current,
            voltage: -((self.pack.rows() - 1) as f64) * w.link * current,
            cells: Vec::with_capacity(self.branches.len()),
        };
        for row in self.branches.chunks(self.pack.beside) {
            let own = share(row, w.rail, w.feed, current);
            out.voltage += own.voltage;
            out.cells.extend(own.currents);
        }
        out
    }

    /// The current that gives `power`; `None`: there is none.
    fn for_power(&self, power: f64) -> Option<f64> {
        let source = self.at(0.0).voltage;
        let resistance = source - self.at(1.0).voltage;
        let root = source * source - 4.0 * resistance * power;
        // The smaller of the two; written so that no digits are lost.
        (root >= 0.0 && source > 0.0).then(|| 2.0 * power / (source + root.sqrt()))
    }

    /// W lost in the joints, rails and links.
    fn lost(&self, d: &Drawn) -> f64 {
        let w = &self.pack.wiring;
        let mut out = (self.pack.rows() - 1) as f64 * w.link * d.whole * d.whole;
        for row in d.cells.chunks(self.pack.beside) {
            out += w.joint * row.iter().map(|i| i * i).sum::<f64>();
            let mut before = 0.0;
            for i in &row[..row.len() - 1] {
                before += i;
                let behind = d.whole - before;
                out += w.rail
                    * match w.feed {
                        Feed::OneEnd => 2.0 * behind * behind,
                        Feed::BothEnds => behind * behind + before * before,
                    };
            }
        }
        out
    }
}

/// Draws `load` from `pack`. About `kept` moments are given back.
pub fn run(
    pack: &Pack,
    load: &Load,
    cooling: &Cooling,
    start: Start,
    kept: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Outcome, BatteryError> {
    pack.check()?;
    load.check()?;
    let count = pack.cells.len();
    cooling.check(count)?;
    if !(0.0..=1.0).contains(&start.charge) || !(start.kelvin > 0.0 && start.kelvin.is_finite()) {
        return BatteryError::input("the charge at the start must lie between empty and full");
    }
    let cell = &pack.cell;
    let mut now = Now {
        states: vec![State::rested(cell, start.charge, start.kelvin); count],
        time: 0.0,
    };
    let mut keeper = Keeper {
        moments: Vec::new(),
        most: 2 * kept.max(2),
        every: 1,
        met: 0,
        last_stays: true,
    };
    let mut sums = vec![
        CellSum {
            given: 0.0,
            heat: 0.0,
            hottest: start.kelvin,
            most_current: 0.0,
            lowest: cell.open.at(start.charge),
        };
        count
    ];
    let (mut energy, mut given, mut in_wiring, mut cooled) = (0.0, 0.0, 0.0, 0.0);
    let (mut lost, mut turned, mut moved) = (0.0, 0.0, 0.0);
    // Counted step by step: what a lagging part holds has no closed form when
    // its values change with the charge.
    let mut held = 0.0;
    let mut warmest_surface = start.kelvin;
    let mut warmest = start.kelvin;
    let mut wanted = FIRST;
    let mut near_end = false;
    let mut work = 0;
    let end = loop {
        if stopped() {
            return Err(BatteryError::Stopped);
        }
        work += count;
        if work > MOST_WORK {
            return Err(BatteryError::Outside(format!(
                "the load needs too many steps: only {:.0} s were reached; take a shorter time",
                now.time
            )));
        }
        let corner = load.corner(now.time);
        let left = corner - now.time;
        // No sliver is left for the step after.
        let mut step = wanted.min(LONGEST_STEP);
        step = if step > 0.99 * left { left } else { step };
        let asked = load.mean(now.time, now.time + step);
        let answers: Vec<Answer> = (pack.cells.iter().zip(&now.states))
            .map(|(c, s)| Answer::of(cell, *c, s, step))
            .collect();
        let rows = Rows {
            pack,
            branches: (answers.iter())
                .map(|a| Branch {
                    source: a.source,
                    resistance: a.resistance + pack.wiring.joint,
                })
                .collect(),
        };
        let current = match load.draw {
            Draw::Current => Some(asked),
            Draw::Power => rows.for_power(asked),
        };
        let Some(current) = current else {
            if step > SHARP {
                (wanted, near_end) = (0.5 * step, true);
                continue;
            }
            break End::TooWeak;
        };
        let drawn = rows.at(current);
        if !drawn.voltage.is_finite() {
            return Err(BatteryError::NotSolved(
                "the currents were not found".into(),
            ));
        }
        // So much of its charge as the cell that is drawn most.
        let share_of =
            |(i, c): (&f64, &crate::Unlike)| i.abs() * step / (c.capacity * cell.coulombs());
        let most = drawn
            .cells
            .iter()
            .zip(&pack.cells)
            .map(share_of)
            .fold(0.0, kangal_field::larger);
        if most > 1.01 * CHARGE_STEP {
            wanted = step * CHARGE_STEP / most;
            continue;
        }
        let before = now.states.clone();
        let mut made = Vec::with_capacity(count);
        let mut losses = (0.0, 0.0, 0.0);
        for ((a, s), i) in answers.iter().zip(&mut now.states).zip(&drawn.cells) {
            let p = a.pass(s, *i, step);
            made.push((p.lost + p.turned) / step);
            losses.0 += p.lost;
            losses.1 += p.turned;
            losses.2 += p.held;
        }
        let voltages: Vec<f64> = (answers.iter().zip(&now.states).zip(&drawn.cells))
            .map(|((a, s), i)| a.voltage(cell, s, *i))
            .collect();
        if let Some(why) = over(pack, &now.states, &voltages, &drawn.cells) {
            if step > SHARP {
                now.states = before;
                (wanted, near_end) = (0.5 * step, true);
                continue;
            }
            // The state at the end is the one before this last piece.
            now.states = before;
            break why;
        }
        if keeper.moments.is_empty() {
            // At 0 s: the current is there, the lagging parts are not yet.
            let still = vec![0.0; count];
            let first = moment(0.0, &before, &drawn, &still, pack, &answers);
            keeper.keep(first, true);
        }
        let mut kelvin: Vec<f64> = before.iter().map(|s| s.kelvin).collect();
        let to = cooling.pass(cell, &mut kelvin, &made, step);
        now.states
            .iter_mut()
            .zip(&kelvin)
            .for_each(|(s, t)| s.kelvin = *t);
        cooled += to.iter().sum::<f64>();
        for c in 0..count {
            let (i, s) = (drawn.cells[c], &mut sums[c]);
            let first = answers[c].voltage(cell, &before[c], i);
            energy += 0.5 * (first + voltages[c]) * i * step;
            s.given += i * step / HOUR;
            s.heat += made[c] * step;
            s.hottest = s.hottest.max(kelvin[c]);
            s.most_current = s.most_current.max(i.abs());
            s.lowest = s.lowest.min(voltages[c]);
            moved += voltages[c].abs() * i.abs() * step;
            if kelvin[c] > warmest {
                warmest = kelvin[c];
                warmest_surface = Cooling::surface(cell, kelvin[c], to[c] / step);
            }
        }
        let wires = rows.lost(&drawn) * step;
        (energy, in_wiring) = (energy - wires, in_wiring + wires);
        (lost, turned, held) = (lost + losses.0, turned + losses.1, held + losses.2);
        given += current * step / HOUR;
        now.time = if step == left {
            corner
        } else {
            now.time + step
        };
        let done = now.time >= load.longest * (1.0 - 1e-12);
        keeper.keep(
            moment(now.time, &now.states, &drawn, &made, pack, &answers),
            done,
        );
        if done {
            break End::Time;
        }
        wanted = if step == left {
            FIRST
        } else if near_end {
            step
        } else {
            step * GROWS
        };
    };
    if keeper.moments.is_empty() {
        let rest = Drawn {
            whole: 0.0,
            voltage: pack.rows() as f64 * cell.open.at(start.charge),
            cells: vec![0.0; count],
        };
        let states = &now.states;
        keeper.moments.push(Moment {
            time: 0.0,
            current: 0.0,
            voltage: rest.voltage,
            cells: states
                .iter()
                .map(|s| [s.charge, 0.0, 0.0, s.kelvin])
                .collect(),
        });
    }
    let each = || pack.cells.iter().zip(&now.states);
    let from_charge: f64 = each()
        .map(|(c, s)| c.capacity * cell.energy(s.charge, start.charge))
        .sum();
    let rest = from_charge - energy - in_wiring - lost - held;
    let made: f64 = lost + turned;
    let warmed: f64 = each()
        .map(|(_, s)| cell.heat_capacity * (s.kelvin - start.kelvin))
        .sum();
    let heat_scale = made.abs().max(cooled.abs()).max(warmed.abs());
    Ok(Outcome {
        end,
        moments: keeper.moments,
        cells: sums,
        energy,
        given,
        in_wiring,
        cooled,
        balance: rest / f64::max(moved, 1e-9),
        heat_balance: (made - cooled - warmed) / f64::max(heat_scale, 1e-9),
        warmest_surface,
    })
}

struct Now {
    states: Vec<State>,
    time: f64,
}

/// The first cell that went too far.
fn over(pack: &Pack, states: &[State], voltages: &[f64], currents: &[f64]) -> Option<End> {
    let cell = &pack.cell;
    let all = states.iter().zip(voltages).zip(currents).enumerate();
    for (n, ((s, v), i)) in all {
        if s.charge < 0.0 {
            return Some(End::Empty(n));
        }
        if s.charge > 1.0 + 1e-12 {
            return Some(End::Full(n));
        }
        if *i > 0.0 && *v < cell.lowest {
            return Some(End::Lowest(n));
        }
        if *i < 0.0 && *v > cell.highest {
            return Some(End::Highest(n));
        }
    }
    None
}

/// `states` with the voltage of the pack they give at `drawn`.
fn moment(
    time: f64,
    states: &[State],
    drawn: &Drawn,
    made: &[f64],
    pack: &Pack,
    answers: &[Answer],
) -> Moment {
    let w = &pack.wiring;
    let mut voltage = -((pack.rows() - 1) as f64) * w.link * drawn.whole;
    let own: Vec<f64> = (answers.iter().zip(states).zip(&drawn.cells))
        .map(|((a, s), i)| a.voltage(&pack.cell, s, *i) - w.joint * i)
        .collect();
    let rows = own.chunks(pack.beside).zip(drawn.cells.chunks(pack.beside));
    for (volts, amps) in rows {
        voltage += volts[0];
        if w.feed == Feed::BothEnds {
            let mut gathered = 0.0;
            for i in &amps[..amps.len() - 1] {
                gathered += i;
                voltage -= w.rail * gathered;
            }
        }
    }
    let cells = states.iter().zip(&drawn.cells).zip(made);
    Moment {
        time,
        current: drawn.whole,
        voltage,
        cells: cells
            .map(|((s, i), q)| [s.charge, *i, *q, s.kelvin])
            .collect(),
    }
}

/// Keeps moments spread over a time whose length is not known before: when
/// there are too many, every second goes.
struct Keeper {
    moments: Vec<Moment>,
    most: usize,
    every: usize,
    met: usize,
    /// Else the last one is there only until a newer one comes.
    last_stays: bool,
}

impl Keeper {
    fn keep(&mut self, m: Moment, always: bool) {
        if !self.last_stays {
            self.moments.pop();
        }
        self.last_stays = always || self.met % self.every == 0;
        self.met += 1;
        self.moments.push(m);
        if self.moments.len() > self.most {
            let mut n = 0;
            let last = self.moments.len() - 1;
            self.moments.retain(|_| {
                n += 1;
                (n - 1) % 2 == 0 || n - 1 == last
            });
            self.every *= 2;
        }
    }
}
