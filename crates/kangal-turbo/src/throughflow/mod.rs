// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flow through rows of blades from the hub to the casing, as a mean round the turn: in a
//! moment, before a wheel is computed in cells (docs/design/hub-to-tip.md).
//!
//! Stations stand between the rows. Between them the fluid runs along lines of equal shares of
//! the flow; across a row its whirl, its energy and its losses change. At each station the
//! balance of forces along the line from hub to casing decides how fast it goes through.
//!
//! SI units; angles from the way of the fluid, positive with the turning.

mod lines;
mod read;
pub mod single;
mod solve;
#[cfg(test)]
mod tests;

pub use read::{RowRead, StationRead};
pub use solve::solve;

use glam::DVec2;

/// What flows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Medium {
    /// Its density, kg/m³, stays.
    Liquid(f64),
    /// J/(kg K) at constant pressure, and the ratio of the heat capacities.
    Gas { cp: f64, gamma: f64 },
}

/// A value at the hub, half way and at the casing; a parabola between them.
pub type Span = [f64; 3];

/// `v` at the part `x` of the height.
pub fn at_height(v: Span, x: f64) -> f64 {
    let [a, m, b] = v;
    a * (1.0 - x) * (1.0 - 2.0 * x) + m * 4.0 * x * (1.0 - x) + b * x * (2.0 * x - 1.0)
}

/// How the fluid leaves a row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LeavesRow {
    /// Its angle as the row sees it.
    Angle(Span),
    /// Radius times whirl, m²/s.
    Whirl(Span),
}

/// A row of blades between two stations.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// rad/s; 0: it stands. All angles and whirls count against one way of turning.
    pub speed: f64,
    pub leaves: LeavesRow,
    /// Loss of total pressure over what the speed in front brings, as the row sees both.
    pub loss: Span,
    /// Blades and the length of one along the fluid, m, for the diffusion factor; 0: untold.
    pub blades: u32,
    pub chord: f64,
}

/// A line from the hub to the casing: points `(r, z)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    pub hub: DVec2,
    pub casing: DVec2,
    /// The part of the area the layers at both walls take.
    pub blocked: f64,
    /// The row between the station before and this one.
    pub after: Option<Row>,
}

/// What comes at the first station, the same from hub to casing but for its whirl.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comes {
    /// Total pressure, Pa, and total temperature, K.
    pub pressure: f64,
    pub temperature: f64,
    /// Radius times whirl, m²/s.
    pub whirl: Span,
}

/// The direction and the bend of the lines at a place `(r, z)`: angle from the axis, 1/m.
pub type Slope = fn(DVec2) -> [f64; 2];

#[derive(Clone, Debug)]
pub struct Plan {
    pub medium: Medium,
    /// Through the whole ring, kg/s.
    pub flow: f64,
    pub comes: Comes,
    pub stations: Vec<Station>,
    /// Lines of the flow with those on both walls.
    pub lines: usize,
    /// How the lines run at the first and the last station; without it straight on.
    pub ends: Option<Slope>,
    /// No line may still move by more than this part of the height.
    pub tolerance: f64,
    pub rounds: usize,
}

impl Plan {
    pub const LINES: usize = 11;
    pub const TOLERANCE: f64 = 1e-5;
    pub const ROUNDS: usize = 3000;
}

/// The fluid at one place, as a mean round the turn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    /// `(r, z)`
    pub at: DVec2,
    /// Along the lines, and round the axis.
    pub through: f64,
    pub around: f64,
    /// Total enthalpy, J/kg, and entropy, J/(kg K); of a liquid the energy lost, J/kg.
    pub energy: f64,
    pub lost: f64,
    pub total_pressure: f64,
    pub pressure: f64,
    /// K; of a liquid that it came with.
    pub total_temperature: f64,
    pub temperature: f64,
    pub density: f64,
    /// Over the speed of sound; 0 for a liquid.
    pub mach: f64,
}

impl Place {
    pub fn speed(&self) -> f64 {
        self.through.hypot(self.around)
    }

    /// The whirl a row turning with `speed` sees.
    pub fn seen(&self, speed: f64) -> f64 {
        self.around - speed * self.at.x
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// By station, from the hub to the casing.
    pub places: Vec<Vec<Place>>,
    pub rounds: usize,
    /// How far a line still moved, over the height.
    pub moved: f64,
}

/// Why there is no flow to tell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refused {
    /// An input outside its range, by name.
    BadInput(&'static str),
    /// No more than this passes the station of this number, kg/s.
    Choked(usize, f64),
    /// At this station the balance asks the fluid to run back, at this part of the height.
    RunsBack(usize, f64),
    /// The lines did not come to rest: how far one still moved over the height, or by what part
    /// its speed changed.
    Unsettled(f64),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::BadInput(what) => write!(f, "the {what} is outside its range"),
            Refused::Choked(i, most) => write!(
                f,
                "station {} is choked: no more than {most:.4} kg/s pass it",
                i + 1
            ),
            Refused::RunsBack(i, x) => write!(
                f,
                "the flow separates at station {}, at {:.0} % of the height: the turning, the \
                 losses or the shape of the walls ask it to run back there",
                i + 1,
                100.0 * x
            ),
            Refused::Unsettled(m) => write!(
                f,
                "the lines of the flow did not come to rest, the last round still moved one, or changed \
                 its speed, by {:.2} %: more rounds, or stations farther apart",
                100.0 * m
            ),
        }
    }
}

impl std::error::Error for Refused {}
