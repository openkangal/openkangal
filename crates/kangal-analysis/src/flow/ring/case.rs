// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the flow through a wheel of equal blades is computed from.

use super::super::case::{Cells, Stirred};
use super::holes::Holes;
use crate::structure::BodyFace;
use glam::DVec3;
use kangal_flow::{Fluid, Gas};
use kangal_geom::brep::Solid;

/// The flow through one passage of a wheel that repeats around an axis: a fan, a
/// pump, a propeller in a pipe, or a row of vanes that stands still. All passages flow
/// alike. Lengths in mm, else SI units.
#[derive(Clone, Debug)]
pub struct RingCase<'a> {
    /// The wheel with all of its blades, and what stands still around it: a housing
    /// that is round about the axis.
    pub bodies: Vec<&'a Solid>,
    /// Which of them stand still.
    pub still: Vec<bool>,
    pub fluid: Fluid,
    /// A point of the axis, and its direction.
    pub through: DVec3,
    pub axis: DVec3,
    /// rad/s about the direction by the right hand.
    pub speed: f64,
    pub blades: u32,
    /// The fluid comes along the direction of the axis, else against it.
    pub along: bool,
    pub leaves: Leaves,
    /// How far the room goes on before and behind the wheel, over its radius.
    pub before: f64,
    pub behind: f64,
    /// Where the room begins and ends instead, along the way of the fluid from
    /// `through`, mm: halfway to the next row of blades.
    pub cut: [Option<f64>; 2],
    /// Without a housing: from the blades to the pipe around them, mm.
    pub gap: f64,
    /// Cells across the gap over the blades.
    pub gap_cells: u32,
    /// The hub goes on before and behind the wheel as a shaft that turns with it.
    pub hub_goes_on: bool,
    /// What passes all passages together, m³/s, one flow after the other.
    pub flows: Vec<f64>,
    /// It is a gas that is pressed together: the pressures behind the wheel take the
    /// place of the flows. `fluid` is it at rest in front.
    pub pressed: Option<Pressed>,
    /// How far what comes turns with the wheel already, rad from the axis.
    pub swirl: f64,
    pub turbulence: Stirred,
    pub cells: Cells,
    /// Rounds at most, for each flow.
    pub rounds: usize,
}

/// The state of a gas in front of the wheel, brought to rest, and against what it leaves.
#[derive(Clone, Debug, PartialEq)]
pub struct Pressed {
    pub gas: Gas,
    /// Pa and K, absolute.
    pub pressure: f64,
    pub temperature: f64,
    /// Pa, absolute, one after the other.
    pub behind: Vec<f64>,
    /// The walls of the bodies have this temperature, K; `None`: they take no heat.
    pub walls: Option<f64>,
    /// Walls gas is blown in through.
    pub blows: Vec<RingBlow>,
}

/// Gas out of many small holes in a wall, as a film that keeps it cool.
#[derive(Clone, Debug, PartialEq)]
pub struct RingBlow {
    /// The bodies of the case with their faces: on every blade the same.
    pub faces: Vec<BodyFace>,
    pub amount: Blown,
    /// Total temperature as the wall sees it, K.
    pub temperature: f64,
    /// Out of single holes, `None`: evenly out of the whole wall, which is then none any more.
    pub holes: Option<Holes>,
}

/// How much is blown in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Blown {
    /// Through all faces of all blades together, kg/s.
    Mass(f64),
    /// Over the whole wall and not in a hole, m/s; at the total pressure in front.
    Speed(f64),
    /// Of holes: the total pressure behind them, Pa, and how much of what a nozzle without
    /// losses would let through passes them.
    From { pressure: f64, part: f64 },
}

impl Blown {
    pub(super) fn is_some(&self) -> bool {
        let good = |v: f64| v.is_finite() && v > 0.0;
        match *self {
            Blown::Mass(v) | Blown::Speed(v) => good(v),
            Blown::From { pressure, part } => good(pressure) && good(part) && part <= 1.0,
        }
    }
}

/// Where the fluid leaves the wheel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaves {
    /// On along the axis.
    Along,
    /// Away from the axis, between the housing and a wall behind the wheel.
    Outwards,
}
