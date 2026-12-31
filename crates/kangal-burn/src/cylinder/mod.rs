// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cylinder of a piston engine, by one zone of gas or by two (docs/design/cylinder.md):
//! fuel and air mixed before, a crank that moves the piston, a fire whose course is given, heat
//! to the walls, and valves. SI units, K, angles in rad from the top at which it burns.
//!
//! [`run`] takes it from the closing of the intake to the opening of the exhaust, or over the
//! whole cycle again and again until it repeats. [`knock`] asks afterwards whether the gas not
//! yet burnt would have ignited by itself.

mod crank;
mod fire;
mod gas;
mod gas_change;
mod knock;
mod run;
mod shut;
mod steps;
mod valve;
mod walls;

pub use crank::Crank;
pub use fire::Fire;
pub use gas::{Charge, Stuff};
pub use knock::{knock, waits, Knock, Waits};
pub use run::{run, Flowed, Point, Ran};
pub use valve::{pours, Valve};
pub use walls::Walls;

use crate::BurnError;

/// How the gas is told apart while it burns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zones {
    /// Everything at one temperature.
    One,
    /// The gas not yet burnt, and the burnt gas; one pressure.
    Two,
}

/// The gas before the intake and behind the exhaust, and both valves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breathing {
    /// Pa and K before the intake.
    pub pressure: f64,
    pub temperature: f64,
    /// Pa behind the exhaust.
    pub behind: f64,
    pub intake: Valve,
    pub exhaust: Valve,
}

/// What there is of a cycle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Over {
    /// Both valves shut from one angle to another, the gas at the first of them.
    Shut {
        from: f64,
        to: f64,
        /// Pa
        pressure: f64,
        /// K
        temperature: f64,
        /// Burnt gas left from the cycle before, of the mass.
        left: f64,
    },
    /// The whole cycle of four strokes.
    Whole(Breathing),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cylinder {
    pub crank: Crank,
    /// rad/s
    pub speed: f64,
    pub charge: Charge,
    /// `None`: nothing burns.
    pub fire: Option<Fire>,
    pub zones: Zones,
    /// `None`: no heat goes to them.
    pub walls: Option<Walls>,
    pub over: Over,
    /// The nitric oxide made in the burnt zone too.
    pub nitric: bool,
    /// The longest step, rad.
    pub step: f64,
}

/// Half a degree.
pub const STEP: f64 = 0.5 * std::f64::consts::PI / 180.0;

impl Cylinder {
    /// The part of the cycle in which both valves are shut.
    pub(crate) fn shut(&self) -> [f64; 2] {
        match self.over {
            Over::Shut { from, to, .. } => [from, to],
            Over::Whole(b) => [b.intake.closes - TURNS, b.exhaust.opens],
        }
    }

    pub fn check(&self) -> Result<(), BurnError> {
        self.crank.check()?;
        let good = |v: f64| v > 0.0 && v.is_finite();
        let [from, to] = self.shut();
        let turn = std::f64::consts::PI;
        let gas = match self.over {
            Over::Shut {
                pressure,
                temperature,
                left,
                ..
            } => [
                (good(pressure), "the pressure when the intake closes"),
                (
                    (200.0..2000.0).contains(&temperature),
                    "the temperature when the intake closes",
                ),
                ((0.0..0.9).contains(&left), "the burnt gas left in it"),
            ],
            Over::Whole(b) => {
                b.check()?;
                [
                    (good(b.pressure), "the pressure before the intake"),
                    (
                        (200.0..2000.0).contains(&b.temperature),
                        "the temperature before the intake",
                    ),
                    (good(b.behind), "the pressure behind the exhaust"),
                ]
            }
        };
        let burns = self.fire.map(|f| f.lasts_from_to());
        let own = [
            (good(self.speed), "the speed"),
            (good(self.step), "the step"),
            (
                (-turn..0.0).contains(&from) && to > 0.0 && to <= turn,
                "the angles between which the valves are shut",
            ),
            (
                burns.is_none_or(|[first, _]| first > from),
                "the fire, which begins before the intake is closed",
            ),
            (
                burns.is_none_or(|[_, last]| last < to),
                "the fire, which still burns when the exhaust opens",
            ),
        ];
        let bad = own.into_iter().chain(gas).find(|(is_good, _)| !is_good);
        if let Some((_, what)) = bad {
            return Err(BurnError::BadInput(what));
        }
        self.fire.map_or(Ok(()), |f| f.check())?;
        self.walls.map_or(Ok(()), |w| w.check())
    }
}

impl Breathing {
    fn check(&self) -> Result<(), BurnError> {
        self.intake.check()?;
        self.exhaust.check()?;
        // From the opening of the exhaust to the closing of the intake.
        let whole = self.intake.opens >= self.exhaust.opens
            && self.exhaust.closes <= self.intake.closes
            && self.intake.closes < TURNS;
        match whole {
            true => Ok(()),
            false => Err(BurnError::BadInput("the angles of the valves")),
        }
    }
}

/// Two turns, a cycle of four strokes.
pub const TURNS: f64 = 4.0 * std::f64::consts::PI;

#[cfg(test)]
mod tests;
