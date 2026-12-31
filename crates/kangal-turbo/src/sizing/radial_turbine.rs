// SPDX-License-Identifier: AGPL-3.0-or-later
//! A radial-inflow turbine wheel with radial blades at its rim.
//!
//! Dixon, Hall, *Fluid Mechanics and Thermodynamics of Turbomachinery*,
//! chapter 8: the flow meets the blades with the swirl a slip of the blade
//! number leaves (minimum relative inlet velocity), leaves without swirl,
//! and the outlet keeps Rohlik's limits of its diameters.
//!
//! A small wheel that passes much gas for its speed gets a rim too wide and an
//! outlet almost as large as itself. Its nozzles then turn the gas less, which
//! lets it in faster, and the wheel grows: it does the same work with less
//! swirl, met at a steeper angle, up to the end of the range (20 to 40 degrees)
//! in which radial blades lose nothing at the rim.

use super::{positive, Checks, Gas, Limit, SizingError, Total, Triangle, Warning};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duty {
    pub gas: Gas,
    pub inlet: Total,
    pub mass_flow: f64,
    pub work: f64,
    pub speed: Option<f64>,
    pub diameter: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    pub blades: u32,
    /// Absolute flow angle at the rim from the radial direction; less where
    /// the rim would become too wide.
    pub inlet_angle: f64,
    /// Hub of the outlet over the diameter of the wheel.
    pub hub_ratio: f64,
    pub free_area: f64,
}

/// Outlet over rim diameter for the best efficiency, after Rohlik.
const WIDEST: f64 = 0.7;
/// Small turbochargers pass more flow for their size: their outlets reach
/// this far. Beyond it no room is left for the bend from the rim.
const OPENED: f64 = 0.85;
/// The outlet grows past `WIDEST` rather than let the gas leave faster than
/// this part of the speed of sound (of the gas brought to rest).
const FASTEST: f64 = 0.5;
/// The outlet over the rim diameter a design should not pass.
const LARGEST: f64 = 0.75;
/// The width of the rim over its diameter a design should not pass, and the
/// one the angle of the flow is chosen for.
const WIDEST_RIM: f64 = 0.16;
const ROOMY_RIM: f64 = 0.155;
/// The nozzles turn the gas by this much at least, from the radius, rad.
const LEAST_TURN: f64 = 0.87;
/// The flow may meet the radial blades from behind at this angle, rad.
const STEEPEST: f64 = 0.61;
/// Less swirl than this part of the speed of the rim is not tried.
const LEAST_SWIRL: f64 = 0.5;

impl Default for Choice {
    fn default() -> Choice {
        Choice {
            blades: 12,
            inlet_angle: 72f64.to_radians(),
            hub_ratio: 0.25,
            free_area: 0.92,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RadialTurbine {
    pub speed: f64,
    pub diameter: f64,
    pub width: f64,
    pub hub_diameter: f64,
    pub outlet_diameter: f64,
    pub inlet: Triangle,
    /// Hub, mean and tip of the outlet.
    pub outlet: [Triangle; 3],
    pub outlet_total: Total,
    pub efficiency: f64,
    pub power: f64,
    pub warnings: Vec<Warning>,
}

/// Total-to-static efficiency of the nominal design (Dixon, Hall, §8.6):
/// outlet over rim diameter `ratio`, flow angles at the rim and of the
/// relative flow at the outlet, loss coefficients of nozzles and rotor.
pub fn nominal_efficiency(
    rim_angle: f64,
    outlet_angle: f64,
    ratio: f64,
    nozzles: f64,
    rotor: f64,
) -> f64 {
    let cosec2 = |a: f64| 1.0 / a.sin().powi(2);
    let cot2 = |a: f64| 1.0 / a.tan().powi(2);
    1.0 / (1.0
        + 0.5
            * (nozzles * cosec2(rim_angle)
                + ratio * ratio * (rotor * cosec2(outlet_angle) + cot2(outlet_angle))))
}

pub fn design(duty: &Duty, choice: &Choice) -> Result<RadialTurbine, SizingError> {
    positive(duty.mass_flow, "mass flow")?;
    positive(duty.inlet.t, "inlet temperature")?;
    positive(duty.inlet.p, "inlet pressure")?;
    positive(duty.work, "work")?;
    if choice.blades < 5 || !(0.5..1.45).contains(&choice.inlet_angle) {
        return Err(SizingError::BadInput("blades"));
    }
    let slip = 1.0 - 0.63 * PI / f64::from(choice.blades);
    let best = sized(duty, choice, slip);
    let has_room = |t: &Result<RadialTurbine, SizingError>| {
        let is_steep = |t: &RadialTurbine| t.inlet.relative_angle() >= STEEPEST;
        let is_small = |t: &RadialTurbine| t.outlet_diameter <= LARGEST * t.diameter;
        t.as_ref().is_ok_and(|t| is_small(t) || is_steep(t))
    };
    // With a given diameter a faster wheel would have the same outlet.
    if duty.speed.is_none() || has_room(&best) {
        return best;
    }
    let (mut low, mut high) = (LEAST_SWIRL, slip);
    let mut found = sized(duty, choice, low);
    if !has_room(&found) {
        return best;
    }
    while high - low > 1e-6 {
        let middle = 0.5 * (low + high);
        let next = sized(duty, choice, middle);
        if has_room(&next) {
            (low, found) = (middle, next);
        } else {
            high = middle;
        }
    }
    found
}

/// The wheel whose gas has the part `share` of the speed of the rim there.
fn sized(duty: &Duty, choice: &Choice, share: f64) -> Result<RadialTurbine, SizingError> {
    let gas = &duty.gas;
    let u2 = (duty.work / share).sqrt();
    let outlet_total = |efficiency: f64| {
        let left = 1.0 - duty.work / (gas.cp * duty.inlet.t * efficiency);
        (left > 0.05).then(|| Total {
            t: duty.inlet.t - duty.work / gas.cp,
            p: duty.inlet.p * left.powf(1.0 / gas.exponent()),
        })
    };
    let mut efficiency = 0.82;
    let speed = match (duty.speed, duty.diameter) {
        (Some(s), _) => positive(s, "speed")?,
        (None, Some(d)) => 2.0 * u2 / positive(d, "diameter")?,
        (None, None) => {
            // The speed number radial wheels like best.
            let out = outlet_total(efficiency).ok_or(SizingError::NoWork)?;
            let (_, _, rho) = gas.state(out, 0.0).ok_or(SizingError::NoWork)?;
            0.55 * duty.work.powf(0.75) / (duty.mass_flow / rho).sqrt()
        }
    };
    let r2 = u2 / speed;
    let most = choice.inlet_angle.tan();
    let rim = |turn: f64| {
        let inlet = Triangle {
            blade_speed: u2,
            through: share * u2 / turn,
            swirl: share * u2,
        };
        let (t2, _, rho2) = gas
            .state(duty.inlet, inlet.absolute())
            .ok_or(SizingError::Choked)?;
        let area = 2.0 * PI * r2 * choice.free_area;
        Ok((inlet, t2, duty.mass_flow / (rho2 * inlet.through * area)))
    };
    // The width goes with the tangent of the angle, nearly.
    let (mut turn, mut at_rim) = (most, rim(most)?);
    for _ in 0..20 {
        let next = turn * ROOMY_RIM * 2.0 * r2 / at_rim.2;
        turn = next.clamp(LEAST_TURN.tan().min(most), most);
        at_rim = rim(turn)?;
    }
    let (inlet, t2, width) = at_rim;
    let hub = choice.hub_ratio * r2;
    let mut found = None;
    for _ in 0..30 {
        let total = outlet_total(efficiency).ok_or(SizingError::NoWork)?;
        // An outlet velocity of about a quarter of the rim speed; more when
        // the outlet would grow past its share of the rim, and past that when
        // the gas would become too fast.
        let velocity = |share: f64| {
            let area = PI * ((share * r2).powi(2) - hub * hub) * choice.free_area;
            gas.velocity(total, duty.mass_flow, area, 0.0)
        };
        let fastest = FASTEST * gas.sound(total.t);
        let least = match velocity(WIDEST) {
            Ok(c) if c <= fastest => c,
            _ => velocity(OPENED)?.max(fastest),
        };
        let through = least.max(0.28 * u2);
        let (t3, _, rho3) = gas.state(total, through).ok_or(SizingError::Choked)?;
        let area = duty.mass_flow / (rho3 * through * choice.free_area);
        let tip = (area / PI + hub * hub).sqrt();
        let mean = ((tip * tip + hub * hub) / 2.0).sqrt();
        let outlet = [hub, mean, tip].map(|r| Triangle {
            blade_speed: speed * r,
            through,
            swirl: 0.0,
        });
        // Outlet velocity is not a loss of a total-to-total efficiency.
        let ratio = mean / r2;
        let angle = outlet[1].relative_angle();
        let lost =
            0.10 / inlet.flow_angle().sin().powi(2) + ratio * ratio * 0.5 / angle.sin().powi(2);
        let next = 1.0 / (1.0 + 0.5 * lost);
        found = Some((outlet, tip, total, t3));
        if (next - efficiency).abs() < 1e-10 {
            break;
        }
        efficiency = 0.5 * (next + efficiency);
    }
    let (outlet, tip, total, t3) = found.ok_or(SizingError::NoWork)?;
    let mut checks = Checks::default();
    checks.at_most(Limit::Eye, tip / r2, LARGEST);
    checks.at_most(Limit::TipSpeed, u2, 550.0);
    checks.at_most(Limit::OutletMach, inlet.absolute() / gas.sound(t2), 1.05);
    checks.at_most(Limit::Choking, outlet[2].relative() / gas.sound(t3), 0.9);
    checks.at_most(Limit::Width, width / (2.0 * r2), WIDEST_RIM);
    checks.at_least(Limit::Width, width / (2.0 * r2), 0.02);
    Ok(RadialTurbine {
        speed,
        diameter: 2.0 * r2,
        width,
        hub_diameter: 2.0 * hub,
        outlet_diameter: 2.0 * tip,
        inlet,
        outlet,
        outlet_total: total,
        efficiency,
        power: duty.work * duty.mass_flow,
        warnings: checks.0,
    })
}
