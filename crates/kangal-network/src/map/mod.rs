// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a machine does at any flow and speed, from the points somebody
//! measured, typed or computed. At other states of the gas a map holds for
//! the corrected speed and flow; at speeds between its lines and below them
//! its points move as similar flows do.

mod compressor;
mod pump;
mod turbine;

use crate::substance::Substance;

pub use compressor::{CompressorMap, Place as CompressorPlace};
pub use pump::PumpCurve;
pub use turbine::{Place as TurbinePlace, TurbineMap};

/// A point of a line of constant speed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// kg/s.
    pub flow: f64,
    /// Total pressures: behind over before a compressor, before over behind
    /// a turbine.
    pub ratio: f64,
    pub efficiency: f64,
}

/// Points at one speed, rad/s.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeedLine {
    pub speed: f64,
    pub points: Vec<Point>,
}

/// The state of the gas before the machine a map was made at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MadeAt {
    pub p: f64,
    pub t: f64,
    /// Heat capacity, J/(kg K), and ratio of the capacities.
    pub cp: f64,
    pub gamma: f64,
}

impl MadeAt {
    /// Air of 15 °C and one atmosphere: what the corrected values of maps
    /// are mostly for.
    pub const STANDARD: MadeAt = MadeAt {
        p: 101_325.0,
        t: 288.15,
        cp: 1005.0,
        gamma: 1.4,
    };

    /// J/(kg K).
    fn r(&self) -> f64 {
        self.cp * self.exponent()
    }

    fn exponent(&self) -> f64 {
        (self.gamma - 1.0) / self.gamma
    }

    /// By the speed of sound, which has the gas in it: flows with the same
    /// Mach numbers look the same (S. L. Dixon, C. A. Hall, chapter 2).
    fn corrected(&self, of: &Substance, p: f64, t: f64, speed: f64) -> Corrected {
        let (r, gamma) = match of {
            Substance::Gas(g) => (g.r, g.gamma(t)),
            Substance::Liquid(_) | Substance::Real(_) => (self.r(), self.gamma),
        };
        let warmer = gamma * r * t / (self.gamma * self.r() * self.t);
        Corrected {
            speed: speed / warmer.sqrt(),
            warmer,
            flows: p / self.p * gamma / self.gamma / warmer.sqrt(),
        }
    }
}

/// How a state before the machine is seen by its map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corrected {
    pub speed: f64,
    /// Square of the speed of sound over that of the map: works go with it.
    pub warmer: f64,
    /// Flow over that of the map at the same point.
    pub flows: f64,
}

/// Why typed points are no map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapError {
    /// A line needs two points at least, a map one line.
    TooFew,
    /// A speed, flow, ratio or efficiency that cannot be.
    Value,
    /// Two lines of one speed.
    Twice,
}

/// Rows of speed, flow, ratio and efficiency as lines, the slowest first.
pub fn lines_of(rows: &[[f64; 4]]) -> Result<Vec<SpeedLine>, MapError> {
    let mut lines: Vec<SpeedLine> = Vec::new();
    for [speed, flow, ratio, efficiency] in rows.iter().copied() {
        let point = Point {
            flow,
            ratio,
            efficiency,
        };
        match lines.iter_mut().find(|l| l.speed == speed) {
            Some(line) => line.points.push(point),
            None => lines.push(SpeedLine {
                speed,
                points: vec![point],
            }),
        }
    }
    check(&mut lines)?;
    Ok(lines)
}

fn check(lines: &mut [SpeedLine]) -> Result<(), MapError> {
    if lines.is_empty() || lines.iter().any(|l| l.points.len() < 2) {
        return Err(MapError::TooFew);
    }
    let sound = |l: &SpeedLine| {
        let point = |p: &Point| {
            p.flow.is_finite()
                && p.flow > 0.0
                && p.ratio.is_finite()
                && p.ratio >= 1.0
                && p.efficiency > 0.0
                && p.efficiency <= 1.0
        };
        l.speed.is_finite() && l.speed > 0.0 && l.points.iter().all(point)
    };
    if !lines.iter().all(sound) {
        return Err(MapError::Value);
    }
    lines.sort_by(|a, b| a.speed.total_cmp(&b.speed));
    if lines.windows(2).any(|w| w[0].speed == w[1].speed) {
        return Err(MapError::Twice);
    }
    Ok(())
}

/// The two lines around `speed` and how far it stands between them; beyond
/// the ends the last one alone.
fn between(speeds: &[f64], speed: f64) -> (usize, usize, f64) {
    let i = speeds.partition_point(|s| *s < speed);
    if i == 0 {
        return (0, 0, 0.0);
    }
    if i == speeds.len() {
        return (i - 1, i - 1, 0.0);
    }
    let part = (speed - speeds[i - 1]) / (speeds[i] - speeds[i - 1]);
    (i - 1, i, part)
}
