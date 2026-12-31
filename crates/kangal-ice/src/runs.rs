// SPDX-License-Identifier: AGPL-3.0-or-later
//! Many places of a wall together: what a place does not freeze or dry runs to the next ones.

use crate::{Cold, Found, Spot};
use std::collections::VecDeque;

/// Water that goes round in circles is followed so often.
const ROUNDS: usize = 20;
/// It stands when no more than this part of what lands still changes.
const STILL: f64 = 1e-9;

/// How a place is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Rule {
    /// By the heat of its [`Spot`].
    #[default]
    Free,
    /// A heater holds it at so many °C, above 0.
    Kept(f64),
    /// The body behind it stays cold; told as a mean over so many seconds.
    Cold(Cold, f64),
}

/// A place of the wall.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    /// `comes` and `comes_at` are filled in by [`run`].
    pub spot: Spot,
    pub rule: Rule,
    /// m².
    pub area: f64,
    /// Where its water runs on to, and the part each gets, 1 in all; empty: no way leads on.
    pub next: Vec<(usize, f64)>,
}

/// What came of all.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ran {
    pub found: Vec<Found>,
    /// Water that runs to each place, kg/(m² s).
    pub comes: Vec<f64>,
    /// Heat from inside, W/m².
    pub heat: Vec<f64>,
    /// kg/s: what lands, freezes and dries; what gathers where no way leads on; and what still
    /// went round in circles.
    pub lands: f64,
    pub ice: f64,
    pub dries: f64,
    pub gathers: f64,
    pub circles: f64,
}

/// The order in which water passes the places; those in circles come last.
fn order(places: &[Place]) -> (Vec<usize>, bool) {
    let mut before = vec![0usize; places.len()];
    for p in places {
        for (k, _) in &p.next {
            before[*k] += 1;
        }
    }
    let mut open: VecDeque<usize> = (0..places.len()).filter(|k| before[*k] == 0).collect();
    let mut out = Vec::with_capacity(places.len());
    while let Some(k) = open.pop_front() {
        out.push(k);
        for (n, _) in &places[k].next {
            before[*n] -= 1;
            if before[*n] == 0 {
                open.push_back(*n);
            }
        }
    }
    let circles = out.len() < places.len();
    out.extend((0..places.len()).filter(|k| before[*k] > 0));
    (out, circles)
}

fn settle(spot: &Spot, rule: Rule) -> (Found, f64) {
    match rule {
        Rule::Kept(t) => spot.kept(t),
        Rule::Free => (spot.settle(), spot.heat),
        Rule::Cold(body, time) => {
            let free = spot.settle();
            // What freezes at once anyway does so on a cold body too.
            if free.at < 0.0 {
                return (free, spot.heat);
            }
            let dry = Spot { heat: 0.0, ..*spot };
            let dries = dry.kept(0.0).0.dries;
            let ice = body.ice(&dry, dries, time);
            let found = Found {
                at: 0.0,
                ice,
                runs_on: spot.has() - dries - ice,
                dries,
            };
            (found, 0.0)
        }
    }
}

/// Balances all places, each after those whose water it gets.
pub fn run(places: &[Place]) -> Ran {
    let (order, circles) = order(places);
    let count = places.len();
    let mut out = Ran {
        found: vec![Found::default(); count],
        comes: vec![0.0; count],
        heat: vec![0.0; count],
        lands: places.iter().map(|p| p.spot.lands * p.area).sum(),
        ..Ran::default()
    };
    let mut from: Vec<Vec<(usize, f64)>> = vec![Vec::new(); count];
    for (k, p) in places.iter().enumerate() {
        for (n, part) in &p.next {
            from[*n].push((k, *part));
        }
    }
    let rounds = if circles { ROUNDS } else { 1 };
    for _ in 0..rounds {
        let mut moved = 0.0;
        for k in &order {
            let p = &places[*k];
            let (mut water, mut warm) = (0.0, 0.0);
            for (n, part) in &from[*k] {
                let f = out.found[*n];
                let runs = f.runs_on * places[*n].area * part;
                water += runs;
                warm += runs * f.at;
            }
            let spot = Spot {
                comes: water / p.area,
                comes_at: if water > 0.0 { warm / water } else { 0.0 },
                ..p.spot
            };
            moved += (spot.comes - out.comes[*k]).abs() * p.area;
            out.comes[*k] = spot.comes;
            (out.found[*k], out.heat[*k]) = settle(&spot, p.rule);
        }
        if moved <= STILL * out.lands {
            break;
        }
    }
    for (p, f) in places.iter().zip(&out.found) {
        out.ice += f.ice * p.area;
        out.dries += f.dries * p.area;
        if p.next.is_empty() {
            out.gathers += f.runs_on * p.area;
        }
    }
    out.circles = out.lands - out.ice - out.dries - out.gathers;
    if out.circles.abs() <= 1e-12 * out.lands {
        out.circles = 0.0;
    }
    out
}
