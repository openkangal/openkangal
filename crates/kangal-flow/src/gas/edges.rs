// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the conditions of a case mean on each piece of the boundary, and the
//! state of the gas there.

use super::point::Point;
use super::{Gas, GasCase, GasCondition, GasEntering};
use crate::scheme::Cells;
use crate::{FlowError, Mesh, Motion, Place, Wall, WallHeat};
use glam::DVec3;
use std::collections::BTreeMap;

/// Rounds that look for the speed of a dense gas that enters.
const DRIVEN: usize = 40;

/// What the gas meets at a piece of the boundary.
#[derive(Clone, Copy, Debug)]
pub(super) enum Meets {
    /// Its velocity, how fast it turns (rad/s), whether the gas sticks to it, and
    /// its heat.
    Wall {
        moves: DVec3,
        spin: DVec3,
        sticks: bool,
        heat: Heated,
    },
    /// Total pressure and the direction it comes from.
    Total(f64, DVec3),
    /// kg/(s m²) square to the boundary, and the direction.
    MassFlow(f64, DVec3),
    /// kg/(s m²) out of a wall, square to it, and the velocity of the wall.
    Blows(f64, DVec3),
    Pressure(f64),
    /// A pressure it is drawn to over time, and by which part of what a wave would do.
    Quiet(f64, f64),
    Stream(Point),
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Heated {
    /// Enters the gas, W/m².
    Flux(f64),
    Temperature(f64),
    /// Exchange with what is behind the wall: W/(m² K), its temperature.
    Film(f64, f64),
}

pub(super) struct Edges {
    pub meets: Vec<Meets>,
    pub entering: Vec<GasEntering>,
    /// Over time: what ends that let waves out remember.
    pub last: Option<Last>,
}

pub(super) struct Last {
    /// On the pieces of the boundary at the start of the step.
    pub at: Vec<Point>,
    /// How long that is, s.
    pub step: f64,
    /// Of the region, m.
    pub size: f64,
}

impl Edges {
    pub fn new(mesh: &Mesh, cells: &Cells, case: &GasCase) -> Result<Edges, FlowError> {
        let mut areas: BTreeMap<Place, f64> = BTreeMap::new();
        for b in &mesh.bounds {
            *areas.entry(b.place).or_default() += b.area.length();
        }
        if let Some((p, _)) = case.conditions.iter().find(|c| !areas.contains_key(&c.0)) {
            return Err(FlowError::UnknownPlace(*p));
        }
        let (mut meets, mut entering) = (Vec::new(), Vec::new());
        for (i, c, s) in cells.outer() {
            let place = cells.bounds[i].place;
            let at = cells.centre[c] + cells.bounds[i].offset;
            // Of walls this is never asked for.
            let mut brings = GasEntering::at(300.0);
            meets.push(match case.condition(place) {
                None => without(place, case, at, s.unit)?,
                Some(GasCondition::Wall(w)) => wall(w, case, at, s.unit),
                Some(GasCondition::Symmetry) => slides(),
                Some(GasCondition::Total(p, along, e)) => {
                    brings = *e;
                    Meets::Total(*p, direction(*along, s.unit)?)
                }
                Some(GasCondition::TotalBy(by, e)) => {
                    let own = (by.0)(at);
                    brings = GasEntering {
                        temperature: positive(own.temperature, "absolute temperature")?,
                        ..*e
                    };
                    let p = positive(own.pressure, "absolute pressure")?;
                    Meets::Total(p, direction(Some(own.along), s.unit)?)
                }
                Some(GasCondition::MassFlow(rate, along, e)) => {
                    brings = *e;
                    Meets::MassFlow(rate / areas[&place], direction(*along, s.unit)?)
                }
                Some(GasCondition::Blows(rate, axis, e)) => {
                    brings = *e;
                    Meets::Blows(*rate, axis.map_or(DVec3::ZERO, |a| a.velocity(at)))
                }
                Some(GasCondition::Pressure(p, e)) => {
                    brings = *e;
                    Meets::Pressure(*p)
                }
                Some(GasCondition::Quiet(p, part, e)) => {
                    brings = *e;
                    Meets::Quiet(*p, *part)
                }
                Some(GasCondition::PressureBy(by, e)) => {
                    brings = *e;
                    Meets::Pressure(positive((by.0)(at), "absolute pressure")?)
                }
                Some(GasCondition::Stream(velocity, pressure, e)) => {
                    brings = *e;
                    Meets::Stream(Point {
                        velocity: *velocity,
                        pressure: *pressure,
                        temperature: e.temperature,
                    })
                }
            });
            entering.push(brings);
        }
        Ok(Edges {
            meets,
            entering,
            last: None,
        })
    }

    /// The velocity on a piece of the boundary where the case tells it.
    pub fn velocity(&self, i: usize) -> Option<DVec3> {
        match self.meets[i] {
            Meets::Wall {
                sticks: true,
                moves,
                ..
            } => Some(moves),
            _ => self.stream(i).map(|s| s.velocity),
        }
    }

    /// The free stream on a piece of the boundary.
    pub fn stream(&self, i: usize) -> Option<Point> {
        match self.meets[i] {
            Meets::Stream(s) => Some(s),
            _ => None,
        }
    }

    /// The state on a piece of the boundary with this unit vector out of the cell,
    /// next to the state `q` that the cell carries there.
    pub fn at(&self, i: usize, gas: &Gas, unit: DVec3, q: &Point) -> Point {
        let warm = self.entering[i].temperature;
        match self.meets[i] {
            Meets::Wall {
                moves,
                sticks,
                heat,
                ..
            } => Point {
                velocity: if sticks {
                    moves
                } else {
                    q.velocity - unit * (q.velocity - moves).dot(unit)
                },
                temperature: match heat {
                    Heated::Temperature(t) => t,
                    _ => q.temperature,
                },
                pressure: Struck::new(gas, unit, q, moves).pressure,
            },
            // Gas that presses harder than the reservoir goes back into it.
            Meets::Total(p, _)
                if match gas.dense {
                    None => reaches(gas, unit, q, warm) > gas.sound(warm) / half(gas, warm),
                    Some(_) => Struck::new(gas, unit, q, DVec3::ZERO).pressure > p,
                } =>
            {
                against(gas, unit, q, p, warm)
            }
            Meets::Total(p, along) => reservoir(gas, unit, q, p, warm, along),
            Meets::MassFlow(rate, along) => {
                let (speed, temperature) = driven(gas, q.pressure, rate / -along.dot(unit), warm);
                Point {
                    velocity: along * speed,
                    pressure: q.pressure,
                    temperature,
                }
            }
            Meets::Blows(rate, moves) => {
                let (speed, temperature) = driven(gas, q.pressure, rate, warm);
                Point {
                    velocity: moves - unit * speed,
                    pressure: q.pressure,
                    temperature,
                }
            }
            Meets::Pressure(p) => against(gas, unit, q, p, warm),
            Meets::Quiet(p, part) => match &self.last {
                Some(last) => quiet(gas, unit, q, (&last.at[i], last), (p, part), warm),
                None => against(gas, unit, q, p, warm),
            },
            Meets::Stream(s) => s,
        }
    }
}

/// A wall that gas runs into, or from: a wave without loss goes back from it, and in it
/// the gas takes the velocity of the wall.
pub(super) struct Struck {
    pub pressure: f64,
    /// How much harder the gas presses for each m/s it comes faster, over its density, m/s:
    /// the speed of sound where it comes slowly.
    pub holds: f64,
}

impl Struck {
    pub fn new(gas: &Gas, unit: DVec3, q: &Point, moves: DVec3) -> Struck {
        let sound = q.sound(gas);
        let ratio = gas.stiffness(q.pressure, q.temperature);
        let half = 0.5 * (ratio - 1.0);
        let comes = (q.velocity - moves).dot(unit) / sound;
        // Gas that runs away from a wall never leaves nothing behind.
        let there = (1.0 + half * comes).max(0.1);
        let pressure = q.pressure * there.powf(ratio / half);
        Struck {
            pressure,
            holds: sound * pressure / (q.pressure * there),
        }
    }
}

/// How fast gas of this total temperature goes when `rate` kg/(s m²) of it pass, and its
/// temperature.
fn driven(gas: &Gas, pressure: f64, rate: f64, warm: f64) -> (f64, f64) {
    if gas.dense.is_some() {
        return driven_dense(gas, pressure, rate, warm);
    }
    let a = rate * gas.gas_constant / pressure;
    // Density times speed is the rate: a square equation for the speed where the heat
    // capacity stays; else that between both temperatures counts.
    let mut cp = gas.heat_capacity_at(warm);
    let (mut speed, mut temperature) = (0.0, warm);
    for _ in 0..if gas.warms.is_some() { 4 } else { 1 } {
        speed = 2.0 * a * warm / (1.0 + (1.0 + 2.0 * a * a * warm / cp).sqrt());
        temperature = warm - 0.5 * speed * speed / cp;
        if warm - temperature > 1e-6 * warm {
            cp = (gas.enthalpy(warm) - gas.enthalpy(temperature)) / (warm - temperature);
        }
    }
    (speed, temperature)
}

/// The same in a dense gas, whose total temperature is that it takes at rest.
fn driven_dense(gas: &Gas, pressure: f64, rate: f64, warm: f64) -> (f64, f64) {
    let (mut speed, mut temperature) = (0.0, warm);
    for _ in 0..DRIVEN {
        speed = rate / gas.density_at(pressure, temperature);
        let now = Point {
            velocity: DVec3::X * speed,
            pressure,
            temperature,
        };
        let miss = warm - gas.at_rest(&now).1;
        temperature = (temperature + miss).max(0.5 * temperature);
        if !(miss.abs() > 1e-10 * warm) {
            break;
        }
    }
    (speed, temperature)
}

/// Half of what the ratio of the heat capacities has above one. Waves see the gas as if
/// it stayed what it is at their temperature.
fn half(gas: &Gas, temperature: f64) -> f64 {
    0.5 * (gas.heat_ratio_at(temperature) - 1.0)
}

/// What runs towards the boundary from inside, m/s (the invariant of Riemann), of a gas
/// that stays what it is at the temperature `warm`.
fn reaches(gas: &Gas, unit: DVec3, q: &Point, warm: f64) -> f64 {
    let sound = gas.sound(warm) * (q.temperature / warm).sqrt();
    q.velocity.dot(unit) + sound / half(gas, warm)
}

/// Gas from a reservoir: what runs towards the boundary from inside says how fast
/// it comes.
fn reservoir(gas: &Gas, unit: DVec3, q: &Point, p: f64, warm: f64, along: DVec3) -> Point {
    if gas.dense.is_some() {
        return reservoir_dense(gas, unit, q, (p, warm), along);
    }
    let half = half(gas, warm);
    let square = -along.dot(unit);
    let still = gas.sound(warm);
    let reaches = reaches(gas, unit, q, warm);
    // sound² + half speed² = still², speed square = sound / half - reaches
    let a = half * square * square + 1.0;
    let b = half * reaches;
    let root = (b * b - a * (b * b - half * square * square * still * still)).max(0.0);
    let sound = (b + root.sqrt()) / a;
    let slowest = still / (1.0 + half).sqrt();
    let sound = sound.clamp(slowest, still);
    let speed = ((still * still - sound * sound) / half).max(0.0).sqrt();
    let temperature = gas.at_enthalpy(gas.enthalpy(warm) - 0.5 * speed * speed);
    Point {
        velocity: along * speed,
        pressure: p * gas.pressed_by(warm, temperature),
        temperature,
    }
}

/// The same with a dense gas: of all states the reservoir can send, the one that presses as
/// hard as the gas inside does once it has taken its speed.
fn reservoir_dense(gas: &Gas, unit: DVec3, q: &Point, from: (f64, f64), along: DVec3) -> Point {
    let (p, warm) = from;
    let still = gas.enthalpy_at(p, warm);
    let sends = |pressure: f64| {
        let temperature = gas.going_to(from, pressure);
        let fell = (still - gas.enthalpy_at(pressure, temperature)).max(0.0);
        Point {
            velocity: along * (2.0 * fell).sqrt(),
            pressure,
            temperature,
        }
    };
    let off = |s: &Point| Struck::new(gas, unit, q, s.velocity).pressure - s.pressure;
    // No faster than sound.
    let k = gas.stiffness(p, warm);
    let mut low = p * (2.0 / (k + 1.0)).powf(k / (k - 1.0));
    let mut high = p;
    let (first, last) = (sends(low), sends(high));
    let (mut below, mut above) = (off(&first), off(&last));
    if below <= 0.0 {
        return first;
    }
    if above >= 0.0 {
        return last;
    }
    // Along the line between both ends; an end that stays counts half the next time.
    let mut out = last;
    for _ in 0..DRIVEN {
        let at = (low * above - high * below) / (above - below);
        let moved = (at - out.pressure).abs();
        out = sends(at);
        let now = off(&out);
        if now > 0.0 {
            (low, below) = (at, now);
            above *= 0.5;
        } else {
            (high, above) = (at, now);
            below *= 0.5;
        }
        if now == 0.0 || !(moved > 1e-11 * p) {
            break;
        }
    }
    out
}

/// Pressure and temperature of gas from rest at the pressure and temperature `from` once it goes
/// as fast as `speed`, without loss.
fn going(gas: &Gas, from: (f64, f64), speed: f64) -> (f64, f64) {
    let (p, warm) = from;
    let fell = 0.5 * speed * speed;
    if gas.dense.is_none() {
        let temperature = gas.at_enthalpy(gas.enthalpy(warm) - fell);
        return (p * gas.pressed_by(warm, temperature), temperature);
    }
    let still = gas.enthalpy_at(p, warm);
    let (mut low, mut high) = (0.1 * p, p);
    for _ in 0..DRIVEN {
        let middle = 0.5 * (low + high);
        match still - gas.enthalpy_at(middle, gas.going_to(from, middle)) > fell {
            true => low = middle,
            false => high = middle,
        }
    }
    (high, gas.going_to(from, high))
}

/// An end that lets waves out: what runs back in from it only draws the gas to the pressure
/// (T. J. Poinsot, S. K. Lele, *J. Comput. Phys.* 101, 1992). What it brought at the start of
/// the step is remembered there, for in a step only that much of it changes. As at every open
/// end the pressure and the temperature are those of the gas at rest where it comes in: were it
/// drawn to them as it goes, a steady flow would speed up as soon as time runs.
fn quiet(
    gas: &Gas,
    unit: DVec3,
    q: &Point,
    (before, last): (&Point, &Last),
    (p, part): (f64, f64),
    warm: f64,
) -> Point {
    let (leaves, sound) = (q.velocity.dot(unit), q.sound(gas));
    if leaves >= sound {
        return *q;
    }
    let presses = q.density(gas) * sound;
    let mach = (q.velocity.length() / sound).min(1.0);
    let draws = part * (1.0 - mach * mach) * sound / last.size * last.step;
    let comes = (-before.velocity.dot(unit)).clamp(0.0, sound);
    let from = (p, warm);
    let p = match comes > 0.0 {
        true => going(gas, from, comes).0,
        false => p,
    };
    let out = q.pressure + presses * leaves;
    let back = before.pressure - presses * before.velocity.dot(unit);
    let pressure = ((out + back + draws * p) / (2.0 + draws)).max(0.1 * q.pressure);
    let speed = (out - pressure) / presses;
    if speed < 0.0 {
        return Point {
            velocity: unit * speed,
            pressure,
            temperature: going(gas, from, (-speed).min(sound)).1,
        };
    }
    Point {
        velocity: q.velocity + unit * (speed - leaves),
        pressure,
        temperature: gas.going_to((q.pressure, q.temperature), pressure),
    }
}

/// Gas that leaves against a pressure: it expands or is compressed without loss by
/// a wave that runs back inside, but no further than to the speed of sound, where
/// the pressure behind is no longer felt. What comes back in comes from rest.
fn against(gas: &Gas, unit: DVec3, q: &Point, p: f64, warm: f64) -> Point {
    let (leaves, sound) = (q.velocity.dot(unit), q.sound(gas));
    if leaves >= sound {
        return *q;
    }
    let ratio = gas.stiffness(q.pressure, q.temperature);
    let half = 0.5 * (ratio - 1.0);
    let power = match gas.dense {
        None => gas.gas_constant / gas.heat_capacity_at(q.temperature),
        Some(_) => 2.0 * half / ratio,
    };
    let mut there = sound * (p / q.pressure).powf(0.5 * power);
    let reaches = leaves + sound / half;
    if reaches - there / half > there {
        there = reaches / (1.0 + 1.0 / half);
    }
    let speed = reaches - there / half;
    if speed < 0.0 {
        return reservoir(gas, unit, q, p, warm, -unit);
    }
    let cools = (there / sound).powi(2);
    let pressure = q.pressure * cools.powf(1.0 / power);
    Point {
        velocity: q.velocity + unit * (speed - leaves),
        pressure,
        temperature: match gas.dense {
            None => q.temperature * cools,
            Some(_) => gas.going_to((q.pressure, q.temperature), pressure),
        },
    }
}

fn slides() -> Meets {
    Meets::Wall {
        moves: DVec3::ZERO,
        spin: DVec3::ZERO,
        sticks: false,
        heat: Heated::Flux(0.0),
    }
}

fn without(place: Place, case: &GasCase, at: DVec3, unit: DVec3) -> Result<Meets, FlowError> {
    match place {
        Place::Wall(_) => Ok(wall(&Wall::default(), case, at, unit)),
        Place::Side(_) => Ok(slides()),
        Place::Opening(_) => Err(FlowError::NoCondition(place)),
    }
}

fn wall(w: &Wall, case: &GasCase, at: DVec3, unit: DVec3) -> Meets {
    let mut moves = match w.motion {
        Motion::Still | Motion::Slip => DVec3::ZERO,
        Motion::Sliding(v) => v,
        Motion::Turning(axis) => axis.velocity(at),
    };
    // A wall that does not turn with the region is round about the axis, else the region could
    // not turn. Cut beside a blade its small pieces lean out of the round, and they go on with
    // the cells: told to stand still they would strike the gas like paddles and heat it without
    // end. So square to itself every piece goes with its cell.
    if let Some(axis) = case.turning {
        moves += unit * (axis.velocity(at) - moves).dot(unit);
    }
    Meets::Wall {
        moves,
        spin: match w.motion {
            Motion::Turning(axis) => axis.rate,
            _ => DVec3::ZERO,
        },
        sticks: w.motion != Motion::Slip && case.gas.viscosity > 0.0,
        heat: match &w.heat {
            WallHeat::Insulated => Heated::Flux(0.0),
            WallHeat::Temperature(t) => Heated::Temperature(*t),
            WallHeat::TemperatureBy(t) => Heated::Temperature((t.0)(at)),
            WallHeat::Flux(q) => Heated::Flux(*q),
            WallHeat::FluxBy(q) => Heated::Flux((q.0)(at)),
            WallHeat::Film(h, t) => Heated::Film(*h, *t),
        },
    }
}

fn positive(v: f64, name: &'static str) -> Result<f64, FlowError> {
    if v.is_finite() && v > 0.0 {
        Ok(v)
    } else {
        Err(FlowError::BadInput(name))
    }
}

/// A unit vector into the region.
fn direction(along: Option<DVec3>, unit: DVec3) -> Result<DVec3, FlowError> {
    let along = along.map_or(-unit, |a| a.normalize_or_zero());
    if along.dot(unit) < -0.05 {
        Ok(along)
    } else {
        Err(FlowError::BadInput("the direction the gas enters in"))
    }
}
