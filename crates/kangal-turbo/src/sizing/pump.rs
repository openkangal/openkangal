// SPDX-License-Identifier: AGPL-3.0-or-later
//! The impeller of a single-stage centrifugal pump.
//!
//! Main dimensions after Gülich, *Centrifugal Pumps*, chapter 7 (inlet
//! diameter, outlet width, slip after Wiesner with his factor), the head
//! from Euler's equation; overall efficiency after Anderson's chart
//! formula (Logan, Roy, *Handbook of Turbomachinery*).

use super::{positive, slip_factor, Checks, Limit, SizingError, Triangle, Warning, GRAVITY};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duty {
    pub density: f64,
    pub volume_flow: f64,
    /// Head, m.
    pub head: f64,
    pub speed: f64,
    /// Head above vapour pressure at the inlet, m, when known.
    pub suction_head: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    pub blades: u32,
    /// Blade angle at the outlet from the meridional direction, back.
    pub backsweep: f64,
    pub hub_diameter: Option<f64>,
    /// Added to the flow angle at the inlet.
    pub incidence: f64,
}

impl Default for Choice {
    fn default() -> Choice {
        Choice {
            blades: 6,
            backsweep: 65f64.to_radians(),
            hub_diameter: None,
            incidence: 2f64.to_radians(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pump {
    /// `n √Q / H^¾` in rpm, m³/s and m.
    pub specific_speed: f64,
    pub diameter: f64,
    pub width: f64,
    pub hub_diameter: f64,
    pub eye_diameter: f64,
    pub length: f64,
    /// Hub, mean and tip of the inlet.
    pub inlet: [Triangle; 3],
    /// Blade angles there, from the meridional direction.
    pub blade_inlet: [f64; 3],
    pub outlet: Triangle,
    pub slip: f64,
    pub efficiency: f64,
    pub power: f64,
    /// Head above vapour pressure the pump needs, m.
    pub suction_need: f64,
    pub warnings: Vec<Warning>,
}

/// `n √Q / H^¾` with the speed in rad/s turned to rpm.
pub fn specific_speed(speed: f64, volume_flow: f64, head: f64) -> f64 {
    speed * 30.0 / PI * volume_flow.sqrt() / head.powf(0.75)
}

/// Overall efficiency of a good pump of this flow and speed.
pub fn chart_efficiency(speed: f64, volume_flow: f64, head: f64) -> f64 {
    let gpm = volume_flow * 15_850.323;
    let rpm = speed * 30.0 / PI;
    let ns = rpm * gpm.sqrt() / (head / 0.3048).powf(0.75);
    let off = (2286.0 / ns).log10();
    (0.94 - 0.08955 * (gpm / rpm).powf(-0.21333) - 0.29 * off * off).clamp(0.2, 0.92)
}

/// Theoretical head of an impeller, m (Euler with slip).
pub fn euler_head(outlet: &Triangle) -> f64 {
    outlet.blade_speed * outlet.swirl / GRAVITY
}

pub fn design(duty: &Duty, choice: &Choice) -> Result<Pump, SizingError> {
    positive(duty.density, "density")?;
    positive(duty.volume_flow, "flow")?;
    positive(duty.head, "head")?;
    positive(duty.speed, "speed")?;
    if choice.blades < 3 || !(0.3..1.4).contains(&choice.backsweep) {
        return Err(SizingError::BadInput("blades"));
    }
    let nq = specific_speed(duty.speed, duty.volume_flow, duty.head);
    let x = nq / 100.0;
    let efficiency = chart_efficiency(duty.speed, duty.volume_flow, duty.head);
    let hydraulic = efficiency.sqrt();
    // Leakage through the seals flows through the impeller as well.
    let through = duty.volume_flow / 0.97;
    let slip = 0.98 * slip_factor(f64::from(choice.blades), choice.backsweep);
    let width_ratio = 0.017 + 0.262 * x - 0.08 * x * x + 0.0093 * x * x * x;
    let mut u2 = (2.0 * GRAVITY * duty.head).sqrt();
    let mut flow2 = 0.0;
    for _ in 0..200 {
        let d2 = 2.0 * u2 / duty.speed;
        flow2 = through / (PI * d2 * width_ratio * d2 * 0.92);
        let swirl = slip * u2 - flow2 * choice.backsweep.tan();
        let wanted = GRAVITY * duty.head / (hydraulic * u2);
        let next = u2 * (1.0 + 0.5 * (wanted - swirl) / u2);
        if !(next.is_finite() && next > 0.0) {
            return Err(SizingError::NoWork);
        }
        let settled = (next - u2).abs() < 1e-12 * u2;
        u2 = next;
        if settled {
            break;
        }
    }
    let d2 = 2.0 * u2 / duty.speed;
    let hub = choice.hub_diameter.unwrap_or(0.18 * d2);
    let head_number = 2.0 * GRAVITY * duty.head / (u2 * u2);
    let hub_ratio = hub / d2;
    let eye = 1.1
        * d2
        * (hub_ratio * hub_ratio + 1.48e-3 * head_number * nq.powf(1.33) / 0.97f64.powf(0.67))
            .sqrt();
    if eye >= 0.95 * d2 || eye <= hub {
        return Err(SizingError::NoWork);
    }
    let c1 = through / (PI / 4.0 * (eye * eye - hub * hub));
    let mean = ((eye * eye + hub * hub) / 2.0).sqrt();
    let inlet = [hub, mean, eye].map(|d| Triangle {
        blade_speed: duty.speed * d / 2.0,
        through: c1,
        swirl: 0.0,
    });
    let outlet = Triangle {
        blade_speed: u2,
        through: flow2,
        swirl: slip * u2 - flow2 * choice.backsweep.tan(),
    };
    // Coefficients of a normal inlet of an end-suction pump.
    let w1 = inlet[2].relative();
    let suction_need = (1.1 * c1 * c1 + 0.2 * w1 * w1) / (2.0 * GRAVITY);
    let mut checks = Checks::default();
    if let Some(have) = duty.suction_head {
        checks.at_least(Limit::Cavitation, have, 1.3 * suction_need);
    }
    checks.at_least(Limit::SpeedNumber, nq, 10.0);
    checks.at_most(Limit::SpeedNumber, nq, 90.0);
    checks.at_most(Limit::TipSpeed, u2, 50.0);
    checks.at_most(Limit::Slowing, w1 / outlet.relative(), 1.45);
    Ok(Pump {
        specific_speed: nq,
        diameter: d2,
        width: width_ratio * d2,
        hub_diameter: hub,
        eye_diameter: eye,
        length: (d2 - eye) * (0.25 + 0.35 * x.min(1.0)) + 0.5 * width_ratio * d2,
        inlet,
        blade_inlet: inlet.map(|t| t.relative_angle() - choice.incidence),
        outlet,
        slip,
        efficiency,
        power: duty.density * GRAVITY * duty.volume_flow * duty.head / efficiency,
        suction_need,
        warnings: checks.0,
    })
}
