// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flow through the wheel of a radial compressor at any flow and speed.
//!
//! The method of M. R. Galvas, *Fortran program for predicting off-design
//! performance of centrifugal compressors*, NASA TN D-7487 (1973), with the
//! losses collected by Oh, Yoon and Chung (1997, Proc. IMechE A 211) the
//! sizing uses too: at its own point a sized wheel gives what the sizing
//! says.

use super::compressor::{best_angle, Compressor};
use crate::sizing::{slip_behind, work_slows, Gas, Total};
use std::f64::consts::{PI, TAU};

/// The state behind the wheel and the works that led there, J/kg.
pub(super) struct Behind {
    pub total: Total,
    pub through: f64,
    pub swirl: f64,
    /// Work of the blades.
    pub euler: f64,
    /// Lost inside the wheel.
    pub inside: f64,
    /// Heat of the disc and of the flow that comes back into the wheel.
    pub around: f64,
    /// Of the walls.
    pub friction: f64,
}

/// Why there is no flow through the wheel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stop {
    /// The annulus before the blades, or their passages, are choked.
    Inducer,
    /// The blades do not drive the flow, or lose more than they give.
    NoWork,
}

pub(super) fn through(
    c: &Compressor,
    gas: &Gas,
    inlet: Total,
    flow: f64,
    speed: f64,
) -> Result<Behind, Stop> {
    if flow > c.inducer_choke(gas, inlet, speed) {
        return Err(Stop::Inducer);
    }
    let c1 = gas
        .velocity(inlet, flow, c.inlet_area(), 0.0)
        .map_err(|_| Stop::Inducer)?;
    let (_, _, rho1) = gas.state(inlet, c1).ok_or(Stop::Inducer)?;
    let mean = c.mean();
    let angle = (speed * mean).atan2(c1);
    let relative = |r: f64| c1.hypot(speed * r);
    // What stands square to the best angle is lost.
    let best = best_angle(c.inlet_blade, c.inlet_free);
    let incidence = (relative(mean) * (best - angle).sin()).powi(2) / 2.0;

    let u2 = speed * c.tip;
    let slip = slip_behind(c.acting, c.backsweep, mean / c.tip);
    let area = TAU * c.tip * c.width * c.outlet_free;
    let ratio = c.eye / c.tip;
    let shared = work_slows(c.acting > c.blades);
    let (w_tip, w_hub) = (relative(c.eye), relative(c.hub));
    // Length and hydraulic diameter of a passage.
    let front = 0.5 * ((speed * c.eye).atan2(c1).cos() + (speed * c.hub).atan2(c1).cos());
    let path = PI / 8.0
        * (2.0 * c.tip - (c.eye + c.hub) - c.width + 2.0 * c.length)
        * (2.0 / (front + c.backsweep.cos()));
    let wide = |gap: f64, height: f64| 2.0 * gap * height / (gap + height);
    let hydraulic = 0.5
        * (wide(TAU * mean * angle.cos() / c.blades, c.eye - c.hub)
            + wide(TAU * c.tip * c.backsweep.cos() / c.acting, c.width));

    let mut rho2 = 1.5 * rho1;
    let mut found = None;
    for _ in 0..100 {
        let through = flow / (rho2 * area);
        let swirl = slip * u2 - through * c.backsweep.tan();
        let euler = u2 * swirl;
        if euler <= 0.0 {
            return Err(Stop::NoWork);
        }
        let (c2, w2) = (through.hypot(swirl), through.hypot(u2 - swirl));
        let slowing = w_tip / w2;
        let diffusion = 1.0 - w2 / w_tip
            + shared * euler
                / (u2 * u2)
                / (slowing * (c.acting / PI * (1.0 - ratio) + 2.0 * ratio));
        let warm = inlet.t + euler / gas.cp;
        let viscosity = gas.viscosity((warm - c2 * c2 / (2.0 * gas.cp)).max(0.3 * warm));
        let w = (2.0 * w2 + w_tip + w_hub) / 4.0;
        let friction = 0.0412 * (rho2 * w * hydraulic / viscosity).powf(-0.1925);
        let skin = 2.0 * friction * path / hydraulic * w * w;
        let loading = 0.05 * (diffusion * u2).powi(2);
        let leaking = 4.0 * PI / (c.width * c.acting) * (c.eye.powi(2) - c.hub.powi(2))
            / ((c.tip - c.eye) * (1.0 + rho2 / rho1));
        let gap = 0.6 * c.clearance / c.width * swirl * (leaking * swirl * c1).sqrt();
        let reynolds = rho2 * u2 * c.tip / viscosity;
        let drag = if reynolds < 3e5 {
            2.67 / reynolds.sqrt()
        } else {
            0.0622 / reynolds.powf(0.2)
        };
        let disc = drag * 0.5 * (rho1 + rho2) * c.tip.powi(2) * u2.powi(3) / (4.0 * flow);
        let back = 8e-5 * (3.5 * swirl.atan2(through).powi(3)).sinh() * (diffusion * u2).powi(2);
        let inside = incidence + loading + skin + gap;
        // Near no flow at all the correlations grow without a limit.
        let around = disc.min(euler) + back.min(0.3 * euler);
        let total = Total {
            t: inlet.t + (euler + around) / gas.cp,
            p: inlet.p
                * (1.0 + (euler - inside).max(0.05 * euler) / (gas.cp * inlet.t))
                    .powf(1.0 / gas.exponent()),
        };
        let (_, _, next) = gas.state(total, c2).ok_or(Stop::NoWork)?;
        let settled = (next - rho2).abs() < 1e-10 * rho2;
        rho2 = 0.5 * (rho2 + next);
        found = Some(Behind {
            total,
            through,
            swirl,
            euler,
            inside,
            around,
            friction,
        });
        if settled {
            break;
        }
    }
    found.ok_or(Stop::NoWork)
}
