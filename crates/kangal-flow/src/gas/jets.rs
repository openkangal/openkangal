// SPDX-License-Identifier: AGPL-3.0-or-later
//! Jets out of single holes in a wall, far smaller than a cell or not much larger
//! (docs/design/blade-passage.md, "Rows of holes"). The wall stays a wall; what a hole brings is
//! put into the cells over its mouth, an ellipse for a slanted hole: its mass, its push along its
//! own direction, its energy. The sums are exact whatever the cells are, but cells larger than a
//! third of the hole smear the jet. It brings turbulence as it finds it.

use super::point::{Five, Point};
use super::{Gas, GasCase, GasOpening};
use crate::scheme::Cells;
use crate::{Axis, FlowError, Place};
use glam::DVec3;
use std::collections::BTreeMap;
use std::f64::consts::PI;

/// What sends the gas through a hole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fed {
    /// kg/s
    Mass(f64),
    /// The total pressure behind the hole, Pa, and how much of what a nozzle without losses
    /// would let through passes it: a hole that meets more pressure blows less.
    From { pressure: f64, part: f64 },
}

/// A hole and what comes out of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jet {
    /// The wall it is in, and the middle of its mouth, m.
    pub place: Place,
    pub at: DVec3,
    /// Square to the wall into the gas, and the way of the jet along the wall.
    pub up: DVec3,
    pub along: DVec3,
    /// m
    pub diameter: f64,
    /// Of the hole against the wall, rad; a quarter turn: square to it.
    pub angle: f64,
    pub fed: Fed,
    /// Total temperature as the wall sees it, K.
    pub temperature: f64,
    /// How the wall turns.
    pub turns: Option<Axis>,
}

/// What a jet came to, as one who moves with the wall sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JetSeen {
    pub place: Place,
    pub at: DVec3,
    pub mass: f64,
    /// In the hole, m/s and kg/m³.
    pub speed: f64,
    pub density: f64,
    /// Of the gas two diameters over the wall.
    pub beside: [f64; 2],
    /// It would need more than the speed of sound in the hole: that is taken.
    pub choked: bool,
    /// The edge of a cell at the mouth over the diameter.
    pub cells: f64,
}

impl JetSeen {
    /// Density times speed over that of the gas beside it.
    pub fn blowing(&self) -> f64 {
        self.density * self.speed / (self.beside[1] * self.beside[0]).max(f64::MIN_POSITIVE)
    }

    /// Density times the square of the speed over that of the gas beside it.
    pub fn push(&self) -> f64 {
        self.density * self.speed.powi(2)
            / (self.beside[1] * self.beside[0].powi(2)).max(f64::MIN_POSITIVE)
    }
}

impl Jet {
    /// m²
    fn hole(&self) -> f64 {
        0.25 * PI * self.diameter * self.diameter
    }

    fn mouth(&self) -> f64 {
        self.hole() / self.angle.sin()
    }

    fn way(&self) -> DVec3 {
        self.along * self.angle.cos() + self.up * self.angle.sin()
    }

    /// Points of the mouth, each for the same part of it.
    fn spread(&self) -> impl Iterator<Item = DVec3> + '_ {
        const RINGS: usize = 4;
        const AROUND: usize = 12;
        let long = 0.5 * self.diameter / self.angle.sin();
        let across = self.up.cross(self.along) * (0.5 * self.diameter);
        (0..RINGS * AROUND).map(move |k| {
            let r = (((k / AROUND) as f64 + 0.5) / RINGS as f64).sqrt();
            let (s, c) = (2.0 * PI * ((k % AROUND) as f64 + 0.5) / AROUND as f64).sin_cos();
            self.at + self.along * (long * r * c) + across * (r * s)
        })
    }

    /// What passes against this pressure, kg/s.
    fn passes(&self, gas: &Gas, pressure: f64) -> f64 {
        let (from, part) = match self.fed {
            Fed::Mass(m) => return m,
            Fed::From { pressure, part } => (pressure, part),
        };
        if from <= pressure {
            return 0.0;
        }
        let heat = gas.enthalpy(self.temperature);
        let speed = |t: f64| (2.0 * (heat - gas.enthalpy(t))).max(0.0).sqrt();
        let mut t = gas.after_pressing(self.temperature, pressure / from);
        if speed(t) > gas.sound(t) {
            // As cold as it gets where it reaches the speed of sound, and no colder.
            let (mut cold, mut warm) = (t, self.temperature);
            for _ in 0..60 {
                t = 0.5 * (cold + warm);
                if speed(t) > gas.sound(t) {
                    cold = t;
                } else {
                    warm = t;
                }
            }
        }
        let throat = from / gas.pressed_by(t, self.temperature);
        part * self.hole() * speed(t) * throat / (gas.gas_constant * t)
    }

    /// `mass` in the hole against this pressure, still seen from the wall: speed,
    /// temperature, and whether it would have to be faster than sound.
    fn leaves(&self, gas: &Gas, mass: f64, pressure: f64) -> (f64, f64, bool) {
        let heat = gas.enthalpy(self.temperature);
        let warm = |v: f64| gas.at_enthalpy(heat - 0.5 * v * v);
        let mut v = 0.0f64;
        for _ in 0..60 {
            let t = warm(v);
            let next = mass * gas.gas_constant * t / (pressure * self.hole());
            let most = gas.sound(t);
            if next >= most {
                // The speed of sound at which the gas has cooled down to it.
                let mut own = most;
                for _ in 0..60 {
                    own = 0.5 * (own + gas.sound(warm(own)));
                }
                return (own, warm(own), true);
            }
            if (next - v).abs() <= 1e-12 * next {
                return (next, warm(next), false);
            }
            v = next;
        }
        (v, warm(v), false)
    }
}

struct Own {
    jet: Jet,
    /// The cells over the mouth with their parts of it; one.
    into: Vec<(usize, f64)>,
    /// The cell two diameters over it.
    above: usize,
    moves: DVec3,
    /// See [`JetSeen::cells`].
    size: f64,
}

impl Own {
    /// The pressure over the mouth.
    fn meets(&self, now: &[Point]) -> f64 {
        let own = self.into.iter();
        own.map(|(c, part)| now[*c].pressure * part).sum()
    }
}

pub(super) struct Jets {
    all: Vec<Own>,
}

fn is_unit(v: DVec3) -> bool {
    (v.length() - 1.0).abs() < 1e-6
}

impl Jets {
    pub fn new(cells: &Cells, case: &GasCase) -> Result<Jets, FlowError> {
        if case.gas.dense.is_some() && !case.jets.is_empty() {
            return Err(FlowError::BadInput(
                "jets out of a wall of a gas too dense for the plain gas law",
            ));
        }
        let mut all = Vec::with_capacity(case.jets.len());
        for jet in &case.jets {
            let good = |v: f64| v.is_finite() && v > 0.0;
            let sound = good(jet.diameter) && good(jet.temperature);
            let sound = sound
                && match jet.fed {
                    Fed::Mass(m) => good(m),
                    Fed::From { pressure, part } => good(pressure) && good(part) && part <= 1.0,
                };
            let slanted = jet.angle > 0.05 && jet.angle <= 0.5 * PI + 1e-9;
            let ways = is_unit(jet.up) && is_unit(jet.along) && jet.up.dot(jet.along).abs() < 1e-6;
            if !(sound && slanted && ways && jet.at.is_finite()) {
                return Err(FlowError::BadInput("a jet out of a wall"));
            }
            let own: Vec<(DVec3, usize)> = (cells.bounds.iter())
                .filter(|b| b.place == jet.place)
                .map(|b| (cells.centre[b.cell as usize] + b.offset, b.cell as usize))
                .collect();
            let near = |p: DVec3| {
                let off = |w: &&(DVec3, usize)| w.0.distance_squared(p);
                own.iter().min_by(|a, b| off(a).total_cmp(&off(b)))
            };
            if near(jet.at).is_none() {
                return Err(FlowError::UnknownPlace(jet.place));
            }
            let mut parts: BTreeMap<usize, f64> = BTreeMap::new();
            let points: Vec<DVec3> = jet.spread().collect();
            for p in &points {
                let cell = near(*p).map_or(0, |w| w.1);
                *parts.entry(cell).or_default() += 1.0 / points.len() as f64;
            }
            let over = jet.at + jet.up * (2.0 * jet.diameter);
            let off = |c: &usize| cells.centre[*c].distance_squared(over);
            let above = (0..cells.count()).min_by(|a, b| off(a).total_cmp(&off(b)));
            let size: f64 = parts
                .iter()
                .map(|(c, part)| cells.volume[*c].cbrt() * part)
                .sum();
            all.push(Own {
                jet: *jet,
                into: parts.into_iter().collect(),
                above: above.unwrap_or(0),
                moves: jet.turns.map_or(DVec3::ZERO, |a| a.velocity(jet.at)),
                size: size / jet.diameter,
            });
        }
        Ok(Jets { all })
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// kg/s of all.
    pub fn mass(&self, gas: &Gas, now: &[Point]) -> f64 {
        let own = |o: &Own| o.jet.passes(gas, o.meets(now));
        self.all.iter().map(own).sum()
    }

    /// What each brings per second, whole, and the pressure it meets.
    fn brought(&self, gas: &Gas, now: &[Point]) -> Vec<(Five, Point)> {
        (self.all.iter())
            .map(|o| {
                let pressure = o.meets(now);
                let mass = o.jet.passes(gas, pressure);
                let (speed, temperature, _) = o.jet.leaves(gas, mass, pressure);
                let point = Point {
                    velocity: o.moves + o.jet.way() * speed,
                    pressure,
                    temperature,
                };
                (point.carried(gas, mass), point)
            })
            .collect()
    }

    /// Adds what they bring to what each cell gets too much, and by how much that holds it back.
    pub fn enter(&self, gas: &Gas, now: &[Point], off: &mut [Five], holds: &mut [f64]) {
        if self.is_empty() {
            return;
        }
        for (o, (brings, _)) in self.all.iter().zip(self.brought(gas, now)) {
            for (cell, part) in &o.into {
                off[*cell] += brings * *part;
                holds[*cell] += brings.mass * part / now[*cell].density(gas);
            }
        }
    }

    pub fn seen(&self, gas: &Gas, now: &[Point]) -> Vec<JetSeen> {
        (self.all.iter().zip(self.brought(gas, now)))
            .map(|(o, (brings, point))| {
                let beside = &now[o.above];
                JetSeen {
                    place: o.jet.place,
                    at: o.jet.at,
                    mass: brings.mass,
                    speed: (point.velocity - o.moves).length(),
                    density: point.density(gas),
                    beside: [(beside.velocity - o.moves).length(), beside.density(gas)],
                    choked: o.jet.leaves(gas, brings.mass, point.pressure).2,
                    cells: o.size,
                }
            })
            .collect()
    }

    /// The holes of each wall as an opening of it.
    pub fn openings(&self, gas: &Gas, now: &[Point]) -> Vec<GasOpening> {
        let mut out: BTreeMap<Place, GasOpening> = BTreeMap::new();
        for (o, (brings, q)) in self.all.iter().zip(self.brought(gas, now)) {
            let warm = gas.at_enthalpy(q.total_enthalpy(gas));
            let own = GasOpening {
                place: o.jet.place,
                area: o.jet.mouth(),
                mass_flow: brings.mass,
                pressure: q.pressure,
                total_pressure: q.pressure * gas.pressed_by(q.temperature, warm),
                temperature: q.temperature,
                total_temperature: warm,
                mach: (q.velocity - o.moves).length() / gas.sound(q.temperature),
                energy: brings.energy,
            };
            let Some(all) = out.get_mut(&own.place) else {
                out.insert(own.place, own);
                continue;
            };
            let by_area = own.area / (own.area + all.area);
            let by_mass = own.mass_flow / (own.mass_flow + all.mass_flow).max(f64::MIN_POSITIVE);
            let mix = |a: &mut f64, b: f64, part: f64| *a += (b - *a) * part;
            mix(&mut all.pressure, own.pressure, by_area);
            mix(&mut all.temperature, own.temperature, by_area);
            mix(&mut all.mach, own.mach, by_area);
            mix(&mut all.total_pressure, own.total_pressure, by_mass);
            mix(&mut all.total_temperature, own.total_temperature, by_mass);
            all.area += own.area;
            all.mass_flow += own.mass_flow;
            all.energy += own.energy;
        }
        out.into_values().collect()
    }
}

#[cfg(test)]
#[path = "../gas_jets_tests.rs"]
mod tests;
