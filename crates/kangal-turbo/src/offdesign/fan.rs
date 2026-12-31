// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curve of an axial fan without guide vanes, from its dimensions
//! (docs/design/machine-maps.md, "Fans").
//!
//! Three sections, each with the losses of tested rows of blades after
//! S. Lieblein (NASA SP-36, 1965, chapter VI) and the drag of the walls after
//! Howell. The fluid passes all of them at the same speed. The swirl behind
//! the wheel is still in the pressure told.

use super::curve::CurvePoint;
use crate::sizing::fan::Fan;
use std::f64::consts::{PI, TAU};

/// A row of blades holds the flow while the fastest velocity on it is less
/// than this times the one that leaves.
const STALLS: f64 = 2.0;
/// The curve of the losses has no end there: it is cut.
const MOST: f64 = 2.2;
/// Parts of the area the sections at the hub, mean radius and tip stand for.
const SHARES: [f64; 3] = [1.0 / 6.0, 4.0 / 6.0, 1.0 / 6.0];
/// How uncertain a pressure is, below and above, and when stalled.
const KNOWN: [f64; 2] = [0.10, 0.10];
const STALLED: [f64; 2] = [0.40, 0.10];

/// Angles from the axis against the rotation, rad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// m.
    pub radius: f64,
    pub blade_inlet: f64,
    /// Of the flow that leaves.
    pub leaves: f64,
    /// Chord over the distance between the blades.
    pub solidity: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxialFan {
    pub hub: f64,
    pub tip: f64,
    pub blades: f64,
    /// Between blades and casing, m.
    pub clearance: f64,
    pub rows: [Row; 3],
}

/// One section at one flow, J/kg.
struct Passed {
    work: f64,
    lost: f64,
    /// Fastest velocity on the blade over the one that leaves.
    slowed: f64,
}

impl Row {
    fn passes(&self, through: f64, speed: f64, fan: &AxialFan) -> Passed {
        let u = speed * self.radius;
        let enters = u.atan2(through);
        let swirl = u - through * self.leaves.tan();
        let turned = enters.tan() - self.leaves.tan();
        let (cos1, cos2) = (enters.cos(), self.leaves.cos());
        let askew = (enters - self.blade_inlet).abs().to_degrees();
        let slowed = cos2 / cos1
            * (1.12 + 0.61 * cos1 * cos1 / self.solidity * turned + 0.0117 * askew.powf(1.43));
        // Momentum thickness of the wake over the chord.
        let wake = 0.004 / (1.0 - 1.17 * slowed.clamp(1.0, MOST).ln());
        let w1 = u.hypot(through);
        let profile = wake * self.solidity / cos2 * (cos1 / cos2).powi(2) * w1 * w1;
        let middle = (0.5 * (enters.tan() + self.leaves.tan())).atan();
        let lift = 2.0 / self.solidity * turned * middle.cos();
        let apart = TAU * self.radius / fan.blades;
        let drag = 0.018 * lift * lift + 0.02 * apart / (fan.tip - fan.hub);
        let walls = 0.5 * drag * self.solidity * through * through / middle.cos().powi(3);
        Passed {
            work: u * swirl,
            lost: profile + walls,
            slowed,
        }
    }
}

impl AxialFan {
    pub fn of_sized(sized: &Fan, blades: u32, clearance: f64) -> AxialFan {
        let count = f64::from(blades);
        AxialFan {
            hub: 0.5 * sized.hub_diameter,
            tip: 0.5 * sized.diameter,
            blades: count,
            clearance,
            rows: sized.sections.map(|s| Row {
                radius: s.radius,
                blade_inlet: s.blade_inlet,
                leaves: s.outlet.relative_angle(),
                solidity: s.chord * count / (TAU * s.radius),
            }),
        }
    }

    fn area(&self) -> f64 {
        PI * (self.tip.powi(2) - self.hub.powi(2))
    }

    /// Work and gain, J/kg, and how much the blades at the mean radius slow
    /// the flow.
    fn passes(&self, flow: f64, speed: f64) -> [f64; 3] {
        let through = flow / self.area();
        let all = self.rows.map(|r| r.passes(through, speed, self));
        let mean = |of: fn(&Passed) -> f64| -> f64 {
            all.iter().zip(SHARES).map(|(p, s)| s * of(p)).sum()
        };
        let (work, lost) = (mean(|p| p.work), mean(|p| p.lost));
        let gap = 1.5 * self.clearance / (self.tip - self.hub);
        let gained = work - lost - gap * work.max(0.0);
        [work, gained, all[1].slowed]
    }

    /// Euler's work, J/kg.
    pub fn work(&self, flow: f64, speed: f64) -> f64 {
        self.passes(flow, speed)[0]
    }

    /// The least flow its blades hold at `speed`, m³/s.
    pub fn stalls(&self, speed: f64) -> f64 {
        // At this flow the blades of the mean radius are met along them.
        let mean = &self.rows[1];
        let best = self.area() * speed * mean.radius / mean.blade_inlet.tan();
        let (mut low, mut high) = (0.05 * best, 1.5 * best);
        for _ in 0..60 {
            let half = 0.5 * (low + high);
            match self.passes(half, speed)[2] > STALLS {
                true => low = half,
                false => high = half,
            }
        }
        high
    }

    /// At `flow` m³/s and `speed` rad/s. Below the flow at which it stalls
    /// it is taken to keep that pressure, at the power it takes there.
    pub fn at(&self, flow: f64, speed: f64) -> CurvePoint {
        let stalls = self.stalls(speed);
        let stalled = flow < stalls;
        let [work, gained, _] = self.passes(flow.max(stalls), speed);
        let efficiency = match work > 0.0 {
            true => gained / work * if stalled { flow / stalls } else { 1.0 },
            false => 0.0,
        };
        let off = if stalled { STALLED } else { KNOWN };
        CurvePoint {
            flow,
            gained,
            least: gained - off[0] * gained.abs(),
            most: gained + off[1] * gained.abs(),
            efficiency: efficiency.clamp(0.0, 1.0),
            rough: stalled,
        }
    }
}
