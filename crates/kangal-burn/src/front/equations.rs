// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds at each place of a flat flame: the balance of each gas, that of the
//! heat, and that the same stream passes everywhere.

use super::FrontPoint;
use crate::gas::{Gas, HOTTEST};
use crate::rates::{held, Reaction, Speed};
use crate::transport::{spreading, Spreading};
use crate::{Fuel, Mixture};

/// Warmer than the cold gas by this at the place that holds the flame, K.
const HELD: f64 = 200.0;

/// Below this part of the fuel that was fed, orders below one are led to zero. Some
/// rates rise while the fuel goes: at the very last of it they would jump from their
/// largest to nothing between two places. The first places are too far apart for that.
const FADES: f64 = 0.01;
const FADES_FIRST: f64 = 0.1;

/// The quantities at a place are the temperature, K, the shares of the gases that
/// react, by `gases`, and the stream, kg/(m² s).
pub(super) struct Equations {
    fuel: Fuel,
    pressure: f64,
    cold: f64,
    gases: Vec<Gas>,
    /// Shares of the mass before the flame, of `gases`.
    fed: Vec<f64>,
    /// mol in a kg of the gases that do not react, as they come.
    idle: Mixture,
    density: f64,
    /// Of the amount, before the flame.
    fuel_share: f64,
    fades: f64,
    reactions: Vec<Reaction>,
    /// The place that holds the flame, and its temperature.
    holds: (usize, f64),
    /// How far the slopes carried by the stream are taken from both sides.
    both_sides: Vec<f64>,
}

/// What the equations need at a place.
pub(super) struct Local {
    temperature: f64,
    density: f64,
    /// J/(kg K)
    heat_capacity: f64,
    spreads: Spreading,
    /// Shares of the amount of `gases`, and mol in a kg of all.
    parts: Vec<f64>,
    amount: f64,
    /// kg/(m³ s) of each of `gases`, and W/m³.
    made: Vec<f64>,
    warms: f64,
}

/// Between two places.
struct Between {
    /// W/m²
    heat: f64,
    /// kg/(m² s) of each gas, along the stream.
    gases: Vec<f64>,
    /// W/(m² K) that the spreading gases carry with them.
    carries: f64,
}

impl Equations {
    pub fn new(
        fuel: Fuel,
        fed: Mixture,
        cold: f64,
        pressure: f64,
        reactions: Vec<Reaction>,
    ) -> Equations {
        let mut gases: Vec<Gas> = Vec::new();
        for (g, _) in reactions.iter().flat_map(|r| &r.makes) {
            if !gases.contains(g) {
                gases.push(*g);
            }
        }
        let mass = fed.mass();
        let mut idle = Mixture::default().plus(&fed, 1.0 / mass);
        for g in &gases {
            idle.mol[*g as usize] = 0.0;
        }
        Equations {
            fuel,
            pressure,
            cold,
            fed: (gases.iter())
                .map(|g| fed.get(*g) * g.mass() / mass)
                .collect(),
            gases,
            idle,
            density: fed.density(cold, pressure),
            fuel_share: fed.share(fuel.gas()),
            fades: FADES_FIRST,
            reactions,
            holds: (0, cold),
            both_sides: Vec::new(),
        }
    }

    /// The places are close enough to follow the last of the fuel.
    pub fn is_near(&mut self) {
        self.fades = FADES;
    }

    /// Quantities at a place.
    pub fn count(&self) -> usize {
        self.gases.len() + 2
    }

    /// The number of the stream among them: the last one.
    pub fn stream(&self) -> usize {
        self.gases.len() + 1
    }

    /// What counts as a small change of each.
    pub fn small(&self, q: usize) -> f64 {
        match q {
            0 => 1e-2,
            q if q == self.stream() => 1e-6,
            _ => 1e-7,
        }
    }

    pub fn speed(&self, first: &[f64]) -> f64 {
        first[self.stream()] / self.density
    }

    /// A smooth passage from the cold gas to the burnt one.
    pub fn guess(&self, at: &[f64], burnt: &Mixture, hot: f64) -> Vec<Vec<f64>> {
        let mass = burnt.mass();
        let width = 0.02 * (at[at.len() - 1] - at[0]);
        (at.iter())
            .map(|x| {
                let part = 0.5 * (1.0 + (x / width).tanh());
                let mut out = vec![self.cold + part * (hot - self.cold)];
                for (g, fed) in self.gases.iter().zip(&self.fed) {
                    let end = burnt.get(*g) * g.mass() / mass;
                    out.push(fed + part * (end - fed));
                }
                out.push(0.3 * self.density);
                out
            })
            .collect()
    }

    /// Chooses what is held for the next solution: the place of the flame, and how the
    /// slopes are taken.
    pub fn stand(&mut self, at: &[f64], state: &[Vec<f64>]) {
        let warm = self.cold + HELD;
        let place = (1..at.len() - 1)
            .find(|i| state[*i][0] >= warm)
            .unwrap_or(at.len() / 2);
        self.holds = (place, state[place][0]);
        self.both_sides = (1..at.len() - 1)
            .map(|i| {
                let l = self.local(&state[i]);
                let stream = state[i][self.stream()].abs();
                let passes = stream * l.heat_capacity * (at[i] - at[i - 1]) / l.spreads.heat;
                // From both sides as long as what spreads outruns the stream.
                (2.0 - passes).clamp(0.0, 1.0)
            })
            .collect();
    }

    /// Is this equation one without a change in time?
    pub fn is_fixed(&self, place: usize, q: usize, places: usize) -> bool {
        q == self.stream() || place == 0 || place == places - 1
    }

    fn mixture(&self, s: &[f64]) -> Mixture {
        let mut out = self.idle;
        for (g, y) in self.gases.iter().zip(&s[1..]) {
            out.mol[*g as usize] = y.max(0.0) / g.mass();
        }
        out
    }

    /// At all places.
    pub fn locals(&self, state: &[Vec<f64>]) -> Vec<Local> {
        state.iter().map(|s| self.local(s)).collect()
    }

    fn local(&self, s: &[f64]) -> Local {
        self.local_as(s, None)
    }

    /// Beside a place that is `own`. A small step hardly changes how
    /// heat and gases spread, and that takes longest to find.
    pub fn beside(&self, s: &[f64], own: &Local) -> Local {
        self.local_as(s, Some(own.spreads))
    }

    fn local_as(&self, s: &[f64], spreads: Option<Spreading>) -> Local {
        let t = s[0].clamp(0.5 * self.cold, HOTTEST);
        let mixture = self.mixture(s);
        let mass = mixture.mass();
        let density = mixture.density(t, self.pressure);
        let (mut there, all) = held(&mixture, t, self.pressure);
        // Where a trial used up more than there is, the reaction runs back as fast as
        // it would run with so much: a rate that stood still there would have a kink at
        // nothing, on which the steps of a lean flame never settle.
        let mut over = [false; Gas::COUNT];
        for (g, y) in self.gases.iter().zip(&s[1..]).filter(|(_, y)| **y < 0.0) {
            there[*g as usize] = -y / g.mass() * density;
            over[*g as usize] = true;
        }
        let speed = |s: &Speed| {
            let v = s.fading(&there, self.fades * self.fuel_share * all, t);
            match s.orders.iter().any(|(g, _)| over[*g as usize]) {
                true => -v,
                false => v,
            }
        };
        let mut made = vec![0.0; self.gases.len()];
        let mut warms = 0.0;
        for r in &self.reactions {
            let rate = speed(&r.speed) - r.back.as_ref().map_or(0.0, speed);
            for (g, n) in &r.makes {
                let i = self.gases.iter().position(|o| o == g);
                if let Some(i) = i {
                    made[i] += rate * n * g.mass();
                }
                warms -= rate * n * g.enthalpy(t);
            }
        }
        Local {
            temperature: t,
            density,
            heat_capacity: mixture.heat_capacity(t) / mass,
            spreads: spreads.unwrap_or_else(|| spreading(&mixture, t, self.pressure)),
            parts: self.gases.iter().map(|g| mixture.share(*g)).collect(),
            amount: mixture.amount() / mass,
            made,
            warms,
        }
    }

    /// What spreads from one place to the next.
    fn between(&self, a: (&[f64], &Local), b: (&[f64], &Local), apart: f64) -> Between {
        let middle = |of: &dyn Fn(&Local) -> f64| 0.5 * (of(a.1) + of(b.1));
        let amount = middle(&|l| l.amount);
        let mut gases: Vec<f64> = (self.gases.iter().enumerate())
            .map(|(i, g)| {
                // By the share of the amount, as the coefficients are meant.
                let slope = (b.1.parts[i] - a.1.parts[i]) / apart;
                let goes = middle(&|l| l.density * l.spreads.gases[*g as usize]);
                -goes * g.mass() * amount * slope
            })
            .collect();
        // All together carry no mass: the rest is taken back by share.
        let sum: f64 = gases.iter().sum();
        for (i, j) in gases.iter_mut().enumerate() {
            *j -= 0.5 * (a.0[1 + i] + b.0[1 + i]) * sum;
        }
        let t = 0.5 * (a.1.temperature + b.1.temperature);
        let carries = (self.gases.iter().zip(&gases))
            .map(|(g, j)| j * g.heat_capacity(t) / g.mass())
            .sum();
        Between {
            heat: -middle(&|l| l.spreads.heat) * (b.0[0] - a.0[0]) / apart,
            gases,
            carries,
        }
    }

    /// What is left over of each equation at place `i`, as a change of the quantity in
    /// a second; of the fixed ones in their own units. `all`: [`Equations::locals`].
    pub fn left(&self, at: &[f64], state: &[Vec<f64>], all: &[Local], i: usize) -> Vec<f64> {
        let (n, m) = (at.len(), self.stream());
        let s = &state[i][..];
        let mut out = vec![0.0; self.count()];
        if i == 0 {
            let goes = self.between((s, &all[0]), (&state[1], &all[1]), at[1] - at[0]);
            out[0] = self.cold - s[0];
            for (k, j) in goes.gases.iter().enumerate() {
                // What enters is the fed gas, whatever spreads out against the stream.
                out[1 + k] = self.fed[k] - s[1 + k] - j / s[m].abs().max(1e-6);
            }
        } else if i == n - 1 {
            for q in 0..m {
                out[q] = state[i - 1][q] - s[q];
            }
        } else {
            self.inner(at, state, all, i, &mut out);
        }
        // The stream follows from the temperature at the place that holds the flame,
        // and is handed on to both sides.
        let (place, warm) = self.holds;
        out[m] = match i.cmp(&place) {
            std::cmp::Ordering::Equal => (warm - s[0]) * 1e-3,
            std::cmp::Ordering::Less => state[i + 1][m] - s[m],
            std::cmp::Ordering::Greater => state[i - 1][m] - s[m],
        };
        out
    }

    fn inner(&self, at: &[f64], state: &[Vec<f64>], all: &[Local], i: usize, out: &mut [f64]) {
        let (a, s, b) = (&state[i - 1][..], &state[i][..], &state[i + 1][..]);
        let (la, own, lb) = (&all[i - 1], &all[i], &all[i + 1]);
        let (da, db) = (at[i] - at[i - 1], at[i + 1] - at[i]);
        let before = self.between((a, la), (s, own), da);
        let after = self.between((s, own), (b, lb), db);
        let size = 0.5 * (da + db);
        let both = self.both_sides[i - 1];
        let slope = |q: usize| {
            let (behind, ahead) = ((s[q] - a[q]) / da, (b[q] - s[q]) / db);
            let middle = (behind * db + ahead * da) / (da + db);
            behind + both * (middle - behind)
        };
        let stream = s[self.stream()];
        let holds = own.density * own.heat_capacity;
        let carries = 0.5 * (before.carries + after.carries);
        let middle = 0.5 * ((s[0] - a[0]) / da + (b[0] - s[0]) / db);
        out[0] = (own.warms
            - (after.heat - before.heat) / size
            - carries * middle
            - stream * own.heat_capacity * slope(0))
            / holds;
        for k in 0..self.gases.len() {
            out[1 + k] =
                (own.made[k] - (after.gases[k] - before.gases[k]) / size - stream * slope(1 + k))
                    / own.density;
        }
    }

    pub fn point(&self, at: f64, s: &[f64]) -> FrontPoint {
        let share = |g: Gas| {
            let i = self.gases.iter().position(|o| *o == g);
            i.map_or(0.0, |i| s[1 + i].max(0.0))
        };
        FrontPoint {
            at,
            temperature: s[0],
            fuel: share(self.fuel.gas()),
            oxygen: share(Gas::Oxygen),
            carbon_monoxide: share(Gas::CarbonMonoxide),
        }
    }
}
