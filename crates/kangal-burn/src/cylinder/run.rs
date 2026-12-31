// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cylinder over the part of a cycle with its valves shut, or over whole cycles until they
//! repeat.

use super::gas_change::{change, Held, Lump};
use super::shut::{shut, Begins};
use super::{Breathing, Cylinder, Over, Zones, TURNS};
use crate::BurnError;

/// A cycle repeats when the pressure and the burnt gas left at its start change by less.
const REPEATS: f64 = 1e-4;
const MOST_CYCLES: usize = 50;
/// Burnt gas in the first cycle.
const LEFT: f64 = 0.05;

/// The gas at one angle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// rad
    pub angle: f64,
    /// m³
    pub volume: f64,
    /// Pa
    pub pressure: f64,
    /// The temperature all gas would have together, K.
    pub mean: f64,
    /// Of the gas not yet burnt and of the burnt gas, where they are told apart.
    pub fresh: Option<f64>,
    pub burnt: Option<f64>,
    /// With the valves shut the part of the charge that has burnt, else burnt gas by mass.
    pub share: f64,
    /// To the walls, W/(m² K).
    pub film: f64,
    /// kg
    pub mass: f64,
    /// Of nitric oxide in the dry burnt gas, by amount.
    pub nitric: Option<f64>,
}

/// What went through the valves in a cycle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flowed {
    /// kg from before the intake.
    pub taken: f64,
    /// kg of it that left without burning.
    pub passed: f64,
    /// The mean temperature of what left, K.
    pub warm: f64,
    /// Fresh gas in the cylinder over what the swept volume holds before the intake.
    pub filled: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ran {
    pub course: Vec<Point>,
    /// J in a cycle, on the piston; that against the space behind it comes to nothing.
    pub work: f64,
    pub to_walls: f64,
    /// Of the fuel that burnt, J: with the water left as steam.
    pub heat: f64,
    /// kg in the cylinder while it is shut, and how much of it is burnt gas from before.
    pub mass: f64,
    pub left: f64,
    /// Of fuel in a cycle, kg.
    pub fuel: f64,
    pub flowed: Option<Flowed>,
    /// Of nitric oxide in the dry burnt gas, by amount.
    pub nitric: Option<f64>,
    /// How many cycles it took.
    pub cycles: usize,
}

impl Ran {
    /// Where the pressure is largest.
    pub fn top(&self) -> &Point {
        let all = self.course.iter();
        all.max_by(|a, b| a.pressure.total_cmp(&b.pressure))
            .expect("a run has its start")
    }
}

/// `go` is asked again and again whether to go on.
pub fn run(of: &Cylinder, go: &dyn Fn() -> bool) -> Result<Ran, BurnError> {
    of.check()?;
    let from = of.shut()[0];
    let volume = of.crank.volume(from);
    let begins = |pressure: f64, temperature: f64, left: f64| {
        let gas = of.charge.fresh.with(&of.charge.burnt, left);
        let mass = pressure * volume / (gas.r * temperature);
        Begins {
            mass,
            left,
            energy: mass * gas.energy(temperature),
        }
    };
    match of.over {
        Over::Whole(breathing) => {
            let first = begins(breathing.pressure, breathing.temperature, LEFT);
            whole(of, breathing, first, go)
        }
        Over::Shut {
            pressure,
            temperature,
            left,
            ..
        } => {
            let begins = begins(pressure, temperature, left);
            let mut course = Vec::new();
            let ends = shut(of, of.zones, &begins, &mut course, go)?;
            let charge = begins.mass * (1.0 - left);
            Ok(Ran {
                course,
                work: ends.work,
                to_walls: ends.to_walls,
                heat: ends.burnt * charge * of.charge.heat,
                mass: begins.mass,
                left,
                fuel: charge * of.charge.fuel,
                flowed: None,
                nitric: ends.nitric,
                cycles: 1,
            })
        }
    }
}

fn whole(
    of: &Cylinder,
    breathing: Breathing,
    mut begins: Begins,
    go: &dyn Fn() -> bool,
) -> Result<Ran, BurnError> {
    let mut back = Lump::default();
    // With one zone until it repeats: two change little of what is left for the next cycle.
    let mut zones = Zones::One;
    for cycle in 1..=MOST_CYCLES {
        let mut course = Vec::new();
        let ends = shut(of, zones, &begins, &mut course, go)?;
        let charge = begins.mass * (1.0 - begins.left);
        let fresh = charge * (1.0 - ends.burnt);
        let held = Held {
            fresh,
            burnt: begins.mass - fresh,
            energy: ends.energy,
        };
        let after = change(of, breathing, held, back, &mut course, go)?;
        let mass = after.held.fresh + after.held.burnt;
        let next = Begins {
            mass,
            left: (after.held.burnt / mass).clamp(0.0, 1.0),
            energy: after.held.energy,
        };
        let (first, last) = (course[0].pressure, course[course.len() - 1].pressure);
        let repeats =
            (last / first - 1.0).abs() < REPEATS && (next.left - begins.left).abs() < REPEATS;
        if repeats && zones == of.zones {
            let gone = after.out.fresh + after.out.burnt;
            let part = after.out.burnt / gone;
            let smoke = of.charge.fresh.with(&of.charge.burnt, part);
            let before = breathing.pressure / (of.charge.fresh.r * breathing.temperature);
            return Ok(Ran {
                course,
                work: ends.work + after.work,
                to_walls: ends.to_walls + after.to_walls,
                heat: ends.burnt * charge * of.charge.heat,
                mass: begins.mass,
                left: begins.left,
                fuel: after.taken * of.charge.fuel,
                flowed: Some(Flowed {
                    taken: after.taken,
                    passed: after.out.fresh,
                    warm: smoke.warm_holding(after.out.holds / gone)?,
                    filled: charge / (before * of.crank.swept()),
                }),
                nitric: ends.nitric,
                cycles: cycle,
            });
        }
        if repeats {
            zones = of.zones;
        }
        (begins, back) = (next, after.back);
    }
    Err(BurnError::NotSettled)
}

impl Cylinder {
    /// Cycles in a second.
    pub fn cycles(&self) -> f64 {
        self.speed / TURNS
    }
}
