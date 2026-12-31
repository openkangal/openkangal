// SPDX-License-Identifier: AGPL-3.0-or-later
//! An axial fan rotor, designed as a free vortex.
//!
//! Dixon, Hall, *Fluid Mechanics and Thermodynamics of Turbomachinery*,
//! chapters 3, 5 and 6: Euler's work, Carter's deviation, Lieblein's
//! diffusion factor for the solidity and Howell's drag for the losses.

use super::{positive, Checks, Limit, SizingError, Triangle, Warning};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duty {
    /// Density of the gas, kg/m³.
    pub density: f64,
    pub volume_flow: f64,
    /// Rise of the total pressure, Pa.
    pub pressure: f64,
    pub speed: Option<f64>,
    pub diameter: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    pub blades: u32,
    /// Hub over tip diameter.
    pub hub_ratio: f64,
    pub clearance: f64,
    /// Diffusion factor the solidity is made for.
    pub diffusion: f64,
}

impl Default for Choice {
    fn default() -> Choice {
        Choice {
            blades: 9,
            hub_ratio: 0.4,
            clearance: 0.001,
            diffusion: 0.4,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Section {
    pub radius: f64,
    pub inlet: Triangle,
    pub outlet: Triangle,
    /// Angles of the blade itself, from the axis against the rotation.
    pub blade_inlet: f64,
    pub blade_outlet: f64,
    pub chord: f64,
    /// Chord along the axis.
    pub axial_chord: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fan {
    pub speed: f64,
    pub diameter: f64,
    pub hub_diameter: f64,
    /// Hub, mean, tip; the mean one parts the area in halves.
    pub sections: [Section; 3],
    /// Half way from hub to tip, where a drawn blade has its middle angle.
    pub half_way: Section,
    pub efficiency: f64,
    pub power: f64,
    pub warnings: Vec<Warning>,
}

/// Lieblein's diffusion factor of a rotor section of the given solidity.
pub fn diffusion_factor(inlet: &Triangle, outlet: &Triangle, solidity: f64) -> f64 {
    let (w1, w2) = (inlet.relative(), outlet.relative());
    1.0 - w2 / w1 + (outlet.swirl - inlet.swirl).abs() / (2.0 * solidity * w1)
}

/// Carter's rule: how much less than its blade angle the flow is turned,
/// for the turning the flow needs.
pub(crate) fn deviation(turning: f64, solidity: f64) -> f64 {
    let k = 0.25 / solidity.sqrt();
    k * turning / (1.0 - k)
}

pub fn design(duty: &Duty, choice: &Choice) -> Result<Fan, SizingError> {
    positive(duty.density, "density")?;
    positive(duty.volume_flow, "flow")?;
    positive(duty.pressure, "pressure")?;
    if choice.blades < 2 || !(0.1..0.95).contains(&choice.hub_ratio) {
        return Err(SizingError::BadInput("blades"));
    }
    let free = 1.0 - choice.hub_ratio.powi(2);
    let mut efficiency = 0.85;
    let (speed, tip) = match (duty.speed, duty.diameter) {
        (Some(s), Some(d)) => (positive(s, "speed")?, positive(d, "diameter")? / 2.0),
        (Some(s), None) => {
            // Axial velocity of about 0.3 of the tip speed.
            let s = positive(s, "speed")?;
            (s, (duty.volume_flow / (PI * free * 0.3 * s)).cbrt())
        }
        (None, Some(d)) => {
            // A tip speed that keeps the hub's turning moderate.
            let r = positive(d, "diameter")? / 2.0;
            let u = (duty.pressure / (duty.density * 0.16)).sqrt();
            (u / r, r)
        }
        (None, None) => {
            let u = (duty.pressure / (duty.density * 0.16)).sqrt();
            let r = (duty.volume_flow / (PI * free * 0.3 * u)).sqrt();
            (u / r, r)
        }
    };
    let hub = choice.hub_ratio * tip;
    let through = duty.volume_flow / (PI * free * tip * tip);
    let mean = ((tip * tip + hub * hub) / 2.0).sqrt();
    let radii = [hub, mean, tip, 0.5 * (hub + tip)];
    let mut made = [Section::default(); 4];
    for _ in 0..40 {
        // Free vortex: the same work at every radius.
        let work = duty.pressure / (duty.density * efficiency);
        for (section, r) in made.iter_mut().zip(radii) {
            let u = speed * r;
            let at = |swirl: f64| Triangle {
                blade_speed: u,
                through,
                swirl,
            };
            let (inlet, outlet) = (at(0.0), at(work / u));
            let (w1, w2) = (inlet.relative(), outlet.relative());
            let spare = choice.diffusion - 1.0 + w2 / w1;
            let wanted = if spare > 0.02 {
                outlet.swirl / (2.0 * spare * w1)
            } else {
                2.0
            };
            let solidity = wanted.clamp(0.35, 2.0);
            let (b1, b2) = (inlet.relative_angle(), outlet.relative_angle());
            let blade_outlet = b2 - deviation(b1 - b2, solidity);
            let chord = solidity * 2.0 * PI * r / f64::from(choice.blades);
            *section = Section {
                radius: r,
                inlet,
                outlet,
                blade_inlet: b1,
                blade_outlet,
                chord,
                axial_chord: chord * (0.5 * (b1 + blade_outlet)).cos(),
            };
        }
        let next = estimate(&made[1], choice, tip - hub);
        if (next - efficiency).abs() < 1e-10 {
            break;
        }
        efficiency = 0.5 * (efficiency + next.clamp(0.3, 0.95));
    }
    let [root, middle, top, half_way] = made;
    let sections = [root, middle, top];
    let mut checks = Checks::default();
    for s in &sections {
        let solidity = s.chord * f64::from(choice.blades) / (2.0 * PI * s.radius);
        let df = diffusion_factor(&s.inlet, &s.outlet, solidity);
        checks.at_most(Limit::Diffusion, df, 0.55);
        // A hub that turns the flow past the axis stalls soon.
        checks.at_most(Limit::Loading, s.outlet.swirl / s.inlet.blade_speed, 1.0);
    }
    checks.at_most(Limit::TipSpeed, speed * tip, 120.0);
    checks.0.dedup_by_key(|w| w.limit);
    Ok(Fan {
        speed,
        diameter: 2.0 * tip,
        hub_diameter: 2.0 * hub,
        sections,
        half_way,
        efficiency,
        power: duty.pressure * duty.volume_flow / efficiency,
        warnings: checks.0,
    })
}

/// Efficiency from the drag of the mean section (Howell) and the tip gap.
fn estimate(s: &Section, choice: &Choice, height: f64) -> f64 {
    let (b1, b2) = (
        s.inlet.relative_angle().tan(),
        s.outlet.relative_angle().tan(),
    );
    let middle = (0.5 * (b1 + b2)).atan();
    let spacing = 2.0 * PI * s.radius / f64::from(choice.blades);
    let solidity = s.chord / spacing;
    let lift = 2.0 / solidity * (b1 - b2) * middle.cos();
    let drag = 0.012 + 0.018 * lift * lift + 0.02 * spacing / height;
    let c = s.inlet.through;
    let lost = 0.5 * drag * solidity * c * c / middle.cos().powi(3);
    let work = s.inlet.blade_speed * s.outlet.swirl;
    (1.0 - lost / work) * (1.0 - 1.5 * choice.clearance / height)
}
