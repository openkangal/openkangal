// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flow behind the wheel of a radial compressor: the gap without vanes
//! and the diffuser, with or without vanes (method of NASA TN D-7487; the
//! recovery of the channels is the one the sizing takes).

use super::choked;
use super::compressor::{DiffuserShape, Outlet};
use super::impeller::Behind;
use crate::sizing::{Gas, Total};
use std::f64::consts::TAU;

/// Part of the ideal recovery a channel between vanes reaches, and one
/// between two plain plates.
const RECOVERY: [f64; 2] = [0.75, 0.55];
/// Slow layers in the throat between the vanes.
const THROAT_FREE: f64 = 0.93;

pub(super) struct Outcome {
    /// J/kg.
    pub lost: f64,
    /// Mach number of the flow that meets the vanes.
    pub mach: f64,
}

/// `None` when the flow chokes: in the gap or between the vanes.
pub(super) fn through(
    d: &DiffuserShape,
    gas: &Gas,
    wheel: &Behind,
    tip: f64,
    flow: f64,
) -> Option<Outcome> {
    let t = wheel.total.t;
    let after = |lost: f64| Total {
        t,
        p: wheel.total.p
            * (1.0 - lost / (gas.cp * t))
                .max(0.05)
                .powf(1.0 / gas.exponent()),
    };
    // Swirl keeps its moment; the walls take some of the pressure.
    let swirl = wheel.swirl * tip / d.inlet;
    let c2 = wheel.through.hypot(wheel.swirl);
    let leaving = wheel.swirl.atan2(wheel.through);
    let area = TAU * d.inlet * d.width;
    let (mut rubbed, mut speed, mut angle) = (0.0, 0.0, 0.0);
    for _ in 0..6 {
        let c = gas.velocity(after(rubbed), flow, area, swirl).ok()?;
        (speed, angle) = (c.hypot(swirl), swirl.atan2(c));
        let path = (d.inlet - tip).max(0.0) / (0.5 * (leaving + angle)).cos();
        rubbed = wheel.friction * path / d.width * (0.5 * (c2 + speed)).powi(2);
    }
    let total = after(rubbed);
    let (still, _, _) = gas.state(total, speed)?;
    let (left, recovery, missed) = match d.throat {
        Some(throat) => {
            if flow > choked(gas, total) * throat * THROAT_FREE {
                return None;
            }
            (
                left_speed(d, gas, total, flow, swirl)?,
                RECOVERY[0],
                // What stands square to the vanes is lost.
                (speed * (angle - d.vane_angle).sin()).powi(2) / 2.0,
            )
        }
        None => {
            // The end of the plates may lie so near that nothing is gained.
            let left = left_speed(d, gas, total, flow, swirl)?;
            let end = match d.outlet {
                Outlet::Radius(r) => r,
                Outlet::Area(_) => d.inlet,
            };
            let path = (end - d.inlet).max(0.0) / angle.cos().max(0.05);
            let rubbed = wheel.friction * path / d.width * (0.5 * (speed + left)).powi(2);
            (left, RECOVERY[1], rubbed.min(0.3 * speed * speed))
        }
    };
    let gained = recovery * (1.0 - (left / speed).min(1.0).powi(2));
    Some(Outcome {
        lost: rubbed + missed + (1.0 - gained) * speed * speed / 2.0,
        mach: speed / gas.sound(still),
    })
}

/// The speed behind the diffuser.
fn left_speed(d: &DiffuserShape, gas: &Gas, total: Total, flow: f64, swirl: f64) -> Option<f64> {
    match d.outlet {
        Outlet::Area(area) => gas.velocity(total, flow, area, 0.0).ok(),
        Outlet::Radius(r) => {
            let swirl = swirl * d.inlet / r;
            let c = gas.velocity(total, flow, TAU * r * d.width, swirl).ok()?;
            Some(c.hypot(swirl))
        }
    }
}
