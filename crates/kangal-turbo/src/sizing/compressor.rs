// SPDX-License-Identifier: AGPL-3.0-or-later
//! A radial compressor stage: wheel and diffuser.
//!
//! Work and slip as in Saravanamuttoo, Rogers, Cohen, *Gas Turbine Theory*,
//! chapter 4, and Dixon, Hall, *Fluid Mechanics and Thermodynamics of
//! Turbomachinery*, chapter 7; the losses are the set collected by Oh, Yoon
//! and Chung (1997, Proc. IMechE A 211): blade loading (Coppage), skin
//! friction and clearance (Jansen), disc friction (Daily and Nece),
//! recirculation (Oh).

use super::{
    positive, slip_factor, work_slows, Checks, Gas, Limit, SizingError, Total, Triangle, Warning,
};
use std::f64::consts::{PI, TAU};

/// What the stage has to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duty {
    pub gas: Gas,
    pub inlet: Total,
    pub mass_flow: f64,
    pub pressure_ratio: f64,
    /// Speed or outer diameter; without either the speed that suits a
    /// radial wheel best. The speed wins when both are given.
    pub speed: Option<f64>,
    pub diameter: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Diffuser {
    Vaneless,
    Vaned,
}

/// What the designer chooses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    pub blades: u32,
    /// A splitter between every two full blades, starting this far along.
    pub splitters: Option<f64>,
    pub backsweep: f64,
    /// Meridional velocity at the outlet over the tip speed.
    pub outlet_flow: f64,
    pub hub_diameter: Option<f64>,
    /// Gap between the blades and the casing.
    pub clearance: f64,
    /// Part of the annuli the blades and boundary layers leave free.
    pub free_area: f64,
    /// Thickness of the front edges over the outer diameter. Where they and
    /// the slow layers leave less of the eye than `free_area`, that counts;
    /// 0: not known.
    pub front_thickness: f64,
    pub diffuser: Diffuser,
}

impl Default for Choice {
    fn default() -> Choice {
        Choice {
            blades: 7,
            splitters: Some(0.4),
            backsweep: 35f64.to_radians(),
            outlet_flow: 0.28,
            hub_diameter: None,
            clearance: 0.0003,
            free_area: 0.92,
            front_thickness: 0.0,
            diffuser: Diffuser::Vaned,
        }
    }
}

/// Specific works lost, J/kg: inside the wheel, around it, behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Losses {
    pub loading: f64,
    pub friction: f64,
    pub clearance: f64,
    pub disc: f64,
    pub recirculation: f64,
    pub diffuser: f64,
}

/// The rows of vanes behind the wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiffuserSize {
    pub inlet_diameter: f64,
    pub outlet_diameter: f64,
    pub width: f64,
    pub vanes: u32,
    /// Flow angle at the vanes, from the radial direction.
    pub vane_angle: f64,
    /// The angle the vanes leave the flow at.
    pub exit_angle: f64,
    /// Speed behind the diffuser over the speed at its inlet.
    pub speed_left: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Compressor {
    pub speed: f64,
    pub diameter: f64,
    pub width: f64,
    pub hub_diameter: f64,
    pub eye_diameter: f64,
    /// Part of the eye that is left free.
    pub eye_free: f64,
    pub length: f64,
    pub tip_speed: f64,
    /// At the hub, the mean and the tip of the inlet.
    pub inlet: [Triangle; 3],
    pub outlet: Triangle,
    pub slip: f64,
    pub work: f64,
    pub power: f64,
    pub outlet_total: Total,
    pub losses: Losses,
    /// Estimates, total to total.
    pub wheel_efficiency: f64,
    pub efficiency: f64,
    pub diffuser: DiffuserSize,
    pub warnings: Vec<Warning>,
}

/// How far the vanes of the diffuser turn the flow, rad.
const VANE_TURNING: f64 = 0.35;

/// Speed number `ω √V / Δh^¾` that suits radial compressors best.
const SPEED_NUMBER: f64 = 0.65;

/// Part of the eye the slow layers on its walls leave free.
const EYE_LAYERS: f64 = 0.98;

/// Work of the wheel from its triangles (Euler).
pub fn euler_work(inlet: &Triangle, outlet: &Triangle) -> f64 {
    outlet.blade_speed * outlet.swirl - inlet.blade_speed * inlet.swirl
}

/// The pressure ratio a stage of this efficiency makes of `work`.
pub fn pressure_ratio(gas: &Gas, inlet: Total, work: f64, efficiency: f64) -> f64 {
    (1.0 + efficiency * work / (gas.cp * inlet.t)).powf(1.0 / gas.exponent())
}

/// The eye that keeps the relative inlet velocity lowest, with the axial
/// velocity through it.
///
/// The best of some radii first, then the best between its neighbours: the
/// eye follows a change of the speed without steps, or the search for the
/// efficiency around it would never settle.
fn eye(duty: &Duty, free: f64, speed: f64, hub: f64, outer: f64) -> Option<(f64, f64)> {
    const TRIES: u32 = 400;
    const ROUNDS: u32 = 40;
    let (lo, hi) = (hub * 1.15, outer * 0.85);
    let through = |r: f64| {
        let area = PI * (r * r - hub * hub) * free;
        let c = duty.gas.velocity(duty.inlet, duty.mass_flow, area, 0.0);
        c.ok()
    };
    let relative = |r: f64| through(r).map_or(f64::MAX, |c| c.hypot(speed * r));
    let step = (hi - lo) / f64::from(TRIES);
    let best = (0..=TRIES)
        .map(|k| lo + step * f64::from(k))
        .min_by(|a, b| relative(*a).total_cmp(&relative(*b)))?;
    let (mut a, mut b) = ((best - step).max(lo), (best + step).min(hi));
    for _ in 0..ROUNDS {
        let (p, q) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
        if relative(p) < relative(q) {
            b = q;
        } else {
            a = p;
        }
    }
    let r = 0.5 * (a + b);
    Some((r, through(r)?))
}

/// The part of the eye of `made` its blades leave free: across their own
/// direction, where they take more of it the more they lean. Without this a
/// wheel of thick blades is sized that chokes at its own flow.
fn eye_free(choice: &Choice, made: &Compressor) -> f64 {
    let mean = &made.inlet[1];
    let around = TAU * mean.blade_speed / made.speed * mean.relative_angle().cos();
    let blades = f64::from(choice.blades) * choice.front_thickness * made.diameter;
    let left = EYE_LAYERS * (1.0 - blades / around);
    left.max(0.4).min(choice.free_area)
}

/// Sizes the stage.
pub fn design(duty: &Duty, choice: &Choice) -> Result<Compressor, SizingError> {
    positive(duty.mass_flow, "mass flow")?;
    positive(duty.inlet.t, "inlet temperature")?;
    positive(duty.inlet.p, "inlet pressure")?;
    if !(duty.pressure_ratio.is_finite() && duty.pressure_ratio > 1.01) {
        return Err(SizingError::BadInput("pressure ratio"));
    }
    if !(0.0..1.3).contains(&choice.backsweep) || choice.blades < 3 {
        return Err(SizingError::BadInput("blades"));
    }
    let mut efficiency = 0.75;
    let mut free = choice.free_area;
    let mut result = pass(duty, choice, efficiency, free)?;
    for _ in 0..60 {
        let next = 0.5 * (efficiency + result.efficiency.clamp(0.3, 0.95));
        let left = 0.5 * (free + eye_free(choice, &result));
        if (next - efficiency).abs().max((left - free).abs()) < 1e-10 {
            break;
        }
        (efficiency, free) = (next, left);
        result = pass(duty, choice, efficiency, free)?;
    }
    Ok(result)
}

/// The stage when its efficiency is taken as `guess` and the part `free` of
/// the eye is open.
fn pass(duty: &Duty, choice: &Choice, guess: f64, free: f64) -> Result<Compressor, SizingError> {
    let gas = &duty.gas;
    let ideal = gas.cp * duty.inlet.t * (duty.pressure_ratio.powf(gas.exponent()) - 1.0);
    let work = ideal / guess;
    let full = f64::from(choice.blades);
    let acting = full * (1.0 + choice.splitters.map_or(0.0, |s| 1.0 - s));
    let slip = slip_factor(acting, choice.backsweep);
    let swirl = slip - choice.outlet_flow * choice.backsweep.tan();
    if swirl <= 0.1 {
        return Err(SizingError::NoWork);
    }
    // Disc friction and recirculation heat the gas besides the blades' work.
    const PARASITIC: f64 = 0.04;
    let u2 = (work / (swirl * (1.0 + PARASITIC))).sqrt();
    let (_, _, rho0) = gas.state(duty.inlet, 0.0).ok_or(SizingError::Choked)?;
    let speed = match (duty.speed, duty.diameter) {
        (Some(s), _) => positive(s, "speed")?,
        (None, Some(d)) => 2.0 * u2 / positive(d, "diameter")?,
        (None, None) => SPEED_NUMBER * ideal.powf(0.75) / (duty.mass_flow / rho0).sqrt(),
    };
    let r2 = u2 / speed;
    let hub = choice.hub_diameter.map_or(0.2 * r2, |d| d / 2.0);
    let (eye, c1) = eye(duty, free, speed, hub, r2).ok_or(SizingError::Choked)?;
    let mean = ((eye * eye + hub * hub) / 2.0).sqrt();
    let inlet = [hub, mean, eye].map(|r| Triangle {
        blade_speed: speed * r,
        through: c1,
        swirl: 0.0,
    });
    let outlet = Triangle {
        blade_speed: u2,
        through: choice.outlet_flow * u2,
        swirl: swirl * u2,
    };
    let euler = euler_work(&inlet[1], &outlet);
    let t02 = duty.inlet.t + work / gas.cp;
    // Losses, with the density behind the wheel from its own efficiency.
    let mut wheel_efficiency = 0.88;
    let mut losses = Losses::default();
    let (mut b2, mut state2) = (0.0, (0.0, 0.0, 0.0));
    let (w1, w2) = (inlet[2].relative(), outlet.relative());
    let slowing = w1 / w2;
    let eye_ratio = eye / r2;
    let df = 1.0 - w2 / w1
        + work_slows(acting > full) * euler
            / (u2 * u2)
            / (slowing * (acting / PI * (1.0 - eye_ratio) + 2.0 * eye_ratio));
    let length = 0.36 * 2.0 * r2;
    let (_, _, rho1) = gas.state(duty.inlet, c1).ok_or(SizingError::Choked)?;
    for _ in 0..30 {
        let p02 = duty.inlet.p * pressure_ratio(gas, duty.inlet, euler, wheel_efficiency);
        state2 = gas
            .state(Total { t: t02, p: p02 }, outlet.absolute())
            .ok_or(SizingError::NoWork)?;
        let rho2 = state2.2;
        b2 = duty.mass_flow / (rho2 * outlet.through * TAU * r2 * choice.free_area);
        losses.loading = 0.05 * df * df * u2 * u2;
        let path = PI / 8.0
            * (2.0 * r2 - (eye + hub) - b2 + 2.0 * length)
            * (2.0
                / (0.5 * (inlet[2].relative_angle().cos() + inlet[0].relative_angle().cos())
                    + choice.backsweep.cos()));
        let gap2 = TAU * r2 * choice.backsweep.cos() / acting;
        let wide2 = 2.0 * gap2 * b2 / (gap2 + b2);
        let gap1 = TAU * mean * inlet[1].relative_angle().cos() / full;
        let wide1 = 2.0 * gap1 * (eye - hub) / (gap1 + eye - hub);
        let hydraulic = 0.5 * (wide1 + wide2);
        let w = (2.0 * w2 + w1 + inlet[0].relative()) / 4.0;
        let reynolds = rho2 * u2 * r2 / gas.viscosity(state2.0);
        let cf = 0.0412 * (rho2 * w * hydraulic / gas.viscosity(state2.0)).powf(-0.1925);
        losses.friction = 2.0 * cf * path / hydraulic * w * w;
        losses.clearance = 0.6 * choice.clearance / b2
            * outlet.swirl
            * (4.0 * PI / (b2 * acting) * (eye * eye - hub * hub)
                / ((r2 - eye) * (1.0 + rho2 / rho1))
                * outlet.swirl
                * c1)
                .sqrt();
        let drag = if reynolds < 3e5 {
            2.67 / reynolds.sqrt()
        } else {
            0.0622 / reynolds.powf(0.2)
        };
        losses.disc = drag * 0.5 * (rho1 + rho2) * r2 * r2 * u2.powi(3) / (4.0 * duty.mass_flow);
        losses.recirculation =
            8e-5 * (3.5 * outlet.flow_angle().powi(3)).sinh() * df * df * u2 * u2;
        let inside = losses.loading + losses.friction + losses.clearance;
        wheel_efficiency = ((euler - inside) / euler).clamp(0.3, 0.98);
    }
    let diffuser = diffuser(choice, &outlet, r2, b2);
    let c3 = outlet.absolute() / (diffuser.inlet_diameter / (2.0 * r2));
    // A good channel recovers about three quarters of what an ideal one of
    // its area ratio would; the speed it leaves is lost behind it, in the
    // bend to the combustor or in the volute.
    let recovered = 0.75 * (1.0 - diffuser.speed_left.powi(2));
    losses.diffuser = (1.0 - recovered) * c3 * c3 / 2.0;
    let inside = losses.loading + losses.friction + losses.clearance + losses.diffuser;
    let around = losses.disc + losses.recirculation;
    let efficiency = (euler - inside) / (euler + around);

    let mut checks = Checks::default();
    checks.at_most(Limit::TipSpeed, u2, 480.0);
    let sound1 = gas.sound(gas.state(duty.inlet, c1).map_or(duty.inlet.t, |s| s.0));
    checks.at_most(Limit::InletMach, w1 / sound1, 1.2);
    checks.at_most(Limit::Choking, c1 / sound1, 0.65);
    checks.at_most(
        Limit::OutletMach,
        outlet.absolute() / gas.sound(state2.0),
        1.2,
    );
    checks.at_most(Limit::Slowing, slowing, 1.9);
    checks.at_least(Limit::Width, b2 / (2.0 * r2), 0.02);
    checks.at_most(Limit::Width, b2 / (2.0 * r2), 0.16);
    checks.at_most(Limit::Eye, eye_ratio, 0.75);
    let number = speed * (duty.mass_flow / rho0).sqrt() / ideal.powf(0.75);
    checks.at_least(Limit::SpeedNumber, number, 0.3);
    checks.at_most(Limit::SpeedNumber, number, 1.1);
    Ok(Compressor {
        speed,
        diameter: 2.0 * r2,
        width: b2,
        hub_diameter: 2.0 * hub,
        eye_diameter: 2.0 * eye,
        eye_free: free,
        length,
        tip_speed: u2,
        inlet,
        outlet,
        slip,
        work,
        power: work * duty.mass_flow,
        outlet_total: Total {
            t: t02,
            p: duty.inlet.p * duty.pressure_ratio,
        },
        losses,
        wheel_efficiency,
        efficiency,
        diffuser,
        warnings: checks.0,
    })
}

/// The diffuser that suits the flow leaving the wheel.
fn diffuser(choice: &Choice, outlet: &Triangle, r2: f64, width: f64) -> DiffuserSize {
    // Swirl and radial velocity both fall with the radius, so the angle
    // stays; the vanes pick it up after a gap that calms the wakes.
    let angle = outlet.flow_angle();
    match choice.diffuser {
        Diffuser::Vaneless => DiffuserSize {
            inlet_diameter: 2.0 * r2 * 1.02,
            outlet_diameter: 2.0 * r2 * 1.7,
            width,
            vanes: 0,
            vane_angle: angle,
            exit_angle: angle,
            speed_left: 1.02 / 1.7,
        },
        Diffuser::Vaned => {
            let passing = choice.blades * if choice.splitters.is_some() { 2 } else { 1 };
            // About as many vanes as blades, without a common factor.
            let mut vanes = passing + 1;
            while common_factor(vanes, passing) {
                vanes += 1;
            }
            DiffuserSize {
                inlet_diameter: 2.0 * r2 * 1.1,
                outlet_diameter: 2.0 * r2 * 1.5,
                width,
                vanes,
                vane_angle: angle,
                // The vanes turn the flow back towards the radius.
                exit_angle: angle - VANE_TURNING,
                speed_left: 1.1 / 1.5 * angle.cos() / (angle - VANE_TURNING).cos(),
            }
        }
    }
}

pub(crate) fn common_factor(a: u32, b: u32) -> bool {
    let (mut a, mut b) = (a, b);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a > 1
}
