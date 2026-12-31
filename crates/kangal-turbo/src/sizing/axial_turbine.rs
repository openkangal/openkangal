// SPDX-License-Identifier: AGPL-3.0-or-later
//! An axial turbine stage: guide vanes and rotor.
//!
//! Triangles and annulus as in Saravanamuttoo, Rogers, Cohen, *Gas Turbine
//! Theory*, chapter 7, with a free vortex across the span; losses after
//! Soderberg (Dixon, Hall, chapter 4); blade numbers after Zweifel.

use super::compressor::common_factor;
use super::{positive, Checks, Gas, Limit, SizingError, Total, Triangle, Warning};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duty {
    pub gas: Gas,
    pub inlet: Total,
    pub mass_flow: f64,
    /// Work the stage has to give, J/kg.
    pub work: f64,
    pub speed: f64,
    /// Outer diameter of the blades; without it the diameter for a normal
    /// loading.
    pub tip_diameter: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    /// Axial velocity over the blade speed at the mean radius.
    pub flow: f64,
    /// Work over the square of the mean blade speed, when no diameter is
    /// given.
    pub loading: f64,
    /// Swirl angle left behind the rotor, against the rotation.
    pub outlet_swirl: f64,
    /// Blade height over axial chord.
    pub aspect: f64,
    /// Radial gap over the blade tips.
    pub clearance: f64,
    /// Density of the blades, kg/m³, for the pull on their roots.
    pub density: f64,
    /// Cross-section of the blades at the tip over that at the root; it
    /// shrinks evenly between them.
    pub taper: f64,
    pub free_area: f64,
}

impl Default for Choice {
    fn default() -> Choice {
        Choice {
            flow: 0.85,
            loading: 1.4,
            outlet_swirl: 0.0,
            aspect: 1.3,
            clearance: 0.0003,
            density: 8000.0,
            taper: 0.5,
            free_area: 0.94,
        }
    }
}

/// The flow at one radius of the span.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Section {
    pub radius: f64,
    /// Between guide vanes and rotor, and behind the rotor.
    pub inlet: Triangle,
    pub outlet: Triangle,
    pub reaction: f64,
}

/// One row of blades.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BladeRow {
    pub blades: u32,
    pub chord: f64,
    pub hub_diameter: f64,
    pub tip_diameter: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AxialTurbine {
    /// Hub, mean, tip.
    pub sections: [Section; 3],
    pub vanes: BladeRow,
    pub rotor: BladeRow,
    pub loading: f64,
    pub outlet_total: Total,
    /// Total to total, an estimate.
    pub efficiency: f64,
    pub power: f64,
    pub warnings: Vec<Warning>,
}

/// Degree of reaction from the triangles: the part of the enthalpy drop
/// that falls in the rotor.
pub fn reaction(inlet: &Triangle, outlet: &Triangle) -> f64 {
    let u = inlet.blade_speed;
    // Relative angles against the rotation are positive.
    (outlet.through * outlet.relative_angle().tan() + inlet.through * inlet.relative_angle().tan())
        / (2.0 * u)
}

/// Loss coefficient after Soderberg for a row that turns the flow by
/// `turning`, of height over chord `aspect` and Reynolds number `reynolds`.
pub fn soderberg(turning: f64, aspect: f64, reynolds: f64, rotor: bool) -> f64 {
    let base = 0.04 + 0.06 * (turning.to_degrees() / 100.0).powi(2);
    let shaped = if rotor {
        (1.0 + base) * (0.975 + 0.075 / aspect) - 1.0
    } else {
        (1.0 + base) * (0.993 + 0.021 / aspect) - 1.0
    };
    shaped * (1e5 / reynolds).powf(0.25)
}

/// Loss coefficients of the vanes and of the blades of chord `chord`, each at
/// the Reynolds number of the flow behind it. `inlet` and `outlet` are the
/// total states before and behind the stage.
fn losses(
    gas: &Gas,
    [inlet, outlet]: [Total; 2],
    middle: &Section,
    chord: f64,
    aspect: f64,
) -> Result<[f64; 2], SizingError> {
    let state = |total: Total, c: f64| gas.state(total, c).ok_or(SizingError::Choked);
    let c2 = middle.inlet.absolute();
    let (t2, _, _) = state(inlet, c2)?;
    let (t3, _, rho3) = state(outlet, middle.outlet.absolute())?;
    let (a2, b2, b3) = (
        middle.inlet.flow_angle(),
        -middle.inlet.relative_angle(),
        middle.outlet.relative_angle(),
    );
    let reynolds = |c: f64, t: f64| (rho3 * c * chord / gas.viscosity(t)).max(1e4);
    Ok([
        soderberg(a2, aspect, reynolds(c2, t2), false),
        soderberg(
            b2 + b3,
            aspect,
            reynolds(middle.outlet.relative(), t3),
            true,
        ),
    ])
}

/// Blades after Zweifel: the tangential load of a row in terms of its axial
/// chord is best near 0.8.
fn blade_number(radius: f64, chord: f64, angle_in: f64, angle_out: f64) -> u32 {
    // Angles from the axis; in and out on opposite sides are both positive.
    let spacing = 0.8 * chord
        / (2.0 * angle_out.cos().powi(2) * (angle_in.tan() + angle_out.tan()).abs()).max(0.2);
    ((2.0 * PI * radius / spacing).round() as u32).max(7)
}

/// Sizes the stage; the axial velocity is the same everywhere in it.
pub fn design(duty: &Duty, choice: &Choice) -> Result<AxialTurbine, SizingError> {
    positive(duty.mass_flow, "mass flow")?;
    positive(duty.inlet.t, "inlet temperature")?;
    positive(duty.inlet.p, "inlet pressure")?;
    positive(duty.work, "work")?;
    positive(duty.speed, "speed")?;
    positive(choice.flow, "flow")?;
    positive(choice.taper, "taper")?;
    let gas = &duty.gas;
    let t3 = duty.inlet.t - duty.work / gas.cp;
    if t3 <= 0.3 * duty.inlet.t {
        return Err(SizingError::NoWork);
    }
    let mut efficiency = 0.85;
    let mut made = None;
    for _ in 0..40 {
        let drop = duty.work / (gas.cp * duty.inlet.t * efficiency);
        if drop >= 0.95 {
            return Err(SizingError::NoWork);
        }
        let outlet = Total {
            t: t3,
            p: duty.inlet.p * (1.0 - drop).powf(1.0 / gas.exponent()),
        };
        let stage = pass(duty, choice, outlet)?;
        let next = 0.5 * (efficiency + stage.efficiency.clamp(0.4, 0.95));
        let settled = (next - efficiency).abs() < 1e-10;
        efficiency = next;
        made = Some(stage);
        if settled {
            break;
        }
    }
    made.ok_or(SizingError::NoWork)
}

/// The pull at the root of a blade between the radii `root` and `tip` over its
/// cross-section there: `ρ ω² ∫ A r dr / A(root)` with `A` falling evenly to
/// `taper` of it at the tip.
fn root_pull(density: f64, speed: f64, [root, tip]: [f64; 2], taper: f64) -> f64 {
    let height = tip - root;
    let even = 0.5 * height * (root + tip);
    let spared = height * (1.0 - taper) * (0.5 * root + height / 3.0);
    density * speed.powi(2) * (even - spared)
}

/// The annulus of the rotor's outlet: mean radius and height.
fn annulus(duty: &Duty, choice: &Choice, outlet: Total) -> Result<(f64, f64), SizingError> {
    let gas = &duty.gas;
    let height = |mean: f64| -> Result<f64, SizingError> {
        let through = choice.flow * duty.speed * mean;
        let c = through / choice.outlet_swirl.cos();
        let (_, _, rho) = gas.state(outlet, c).ok_or(SizingError::Choked)?;
        let area = duty.mass_flow / (rho * through * choice.free_area);
        Ok(area / (2.0 * PI * mean))
    };
    match duty.tip_diameter {
        None => {
            let mean = (duty.work / choice.loading).sqrt() / duty.speed;
            Ok((mean, height(mean)?))
        }
        Some(d) => {
            let tip = positive(d, "tip diameter")? / 2.0;
            // The mean radius whose annulus just reaches the tip. Near the
            // axis the slow flow needs a high annulus that reaches it too:
            // the outer one of the two is meant.
            let reach = |mean: f64| height(mean).map_or(f64::INFINITY, |h| mean + h / 2.0);
            const TRIES: u32 = 100;
            let at = |k: u32| tip * (1.0 - 0.5 * f64::from(k) / f64::from(TRIES));
            let k = (1..=TRIES)
                .find(|&k| reach(at(k)) <= tip)
                .ok_or(SizingError::Choked)?;
            let (mut lo, mut hi) = (at(k), at(k - 1));
            for _ in 0..80 {
                let mid = 0.5 * (lo + hi);
                if reach(mid) > tip {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            let mean = 0.5 * (lo + hi);
            let h = height(mean)?;
            // Below this no annulus is left for a shaft and a disc.
            if (mean + h / 2.0 - tip).abs() > 1e-6 * tip || h > mean {
                return Err(SizingError::Choked);
            }
            Ok((mean, h))
        }
    }
}

fn pass(duty: &Duty, choice: &Choice, outlet: Total) -> Result<AxialTurbine, SizingError> {
    let gas = &duty.gas;
    let (mean, height) = annulus(duty, choice, outlet)?;
    let u = duty.speed * mean;
    let through = choice.flow * u;
    let swirl_out = -through * choice.outlet_swirl.tan();
    let swirl_in = duty.work / u + swirl_out;
    let section = |r: f64| {
        let blade_speed = duty.speed * r;
        let at = |swirl: f64| Triangle {
            blade_speed,
            through,
            swirl: swirl * mean / r,
        };
        let (inlet, outlet) = (at(swirl_in), at(swirl_out));
        Section {
            radius: r,
            inlet,
            outlet,
            reaction: reaction(&inlet, &outlet),
        }
    };
    let sections = [mean - height / 2.0, mean, mean + height / 2.0].map(section);
    let [root, middle, _] = sections;

    let (t3, _, _) = gas
        .state(outlet, middle.outlet.absolute())
        .ok_or(SizingError::Choked)?;
    let chord = height / choice.aspect;
    let (a2, b2, b3) = (
        middle.inlet.flow_angle(),
        -middle.inlet.relative_angle(),
        middle.outlet.relative_angle(),
    );
    let vanes = blade_number(mean, chord, 0.0, a2);
    let mut blades = blade_number(mean, chord, b2, b3);
    while common_factor(blades, vanes) {
        blades += 1;
    }
    let (c2, w3) = (middle.inlet.absolute(), middle.outlet.relative());
    let [zn, zr] = losses(gas, [duty.inlet, outlet], &middle, chord, choice.aspect)?;
    let lost = 0.5 * (zn * c2 * c2 + zr * w3 * w3);
    // An open gap costs about one and a half times its part of the height.
    let gap = (1.0 - 1.5 * choice.clearance / height).max(0.5);
    let efficiency = duty.work / (duty.work + lost) * gap;

    let mut checks = Checks::default();
    let loading = duty.work / (u * u);
    checks.at_most(Limit::Loading, loading, 2.2);
    checks.at_least(Limit::HubReaction, root.reaction, 0.0);
    let (t2_hub, _, _) = gas
        .state(duty.inlet, root.inlet.absolute())
        .ok_or(SizingError::Choked)?;
    checks.at_most(
        Limit::InletMach,
        root.inlet.relative() / gas.sound(t2_hub),
        0.85,
    );
    checks.at_most(
        Limit::OutletMach,
        root.inlet.absolute() / gas.sound(t2_hub),
        1.1,
    );
    checks.at_most(
        Limit::Choking,
        middle.outlet.absolute() / gas.sound(t3),
        0.55,
    );
    let (rt, rh) = (mean + height / 2.0, mean - height / 2.0);
    let pull = root_pull(choice.density, duty.speed, [rh, rt], choice.taper) / 1e6;
    checks.at_most(Limit::BladePull, pull, 250.0);
    checks.at_most(Limit::TipSpeed, duty.speed * rt, 500.0);
    let row = |blades: u32| BladeRow {
        blades,
        chord,
        hub_diameter: 2.0 * rh,
        tip_diameter: 2.0 * rt,
    };
    Ok(AxialTurbine {
        sections,
        vanes: row(vanes),
        rotor: row(blades),
        loading,
        outlet_total: outlet,
        efficiency,
        power: duty.work * duty.mass_flow,
        warnings: checks.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against thin slices of the blade, each pulling with its own mass.
    #[test]
    fn a_blade_that_thins_pulls_less() {
        let (density, speed, ends) = (8000.0, 11_000.0, [0.0202, 0.033]);
        for taper in [1.0, 0.65, 0.5, 0.2] {
            const SLICES: u32 = 10_000;
            let height = ends[1] - ends[0];
            let slices = (0..SLICES).map(|k| {
                let part = (f64::from(k) + 0.5) / f64::from(SLICES);
                (1.0 - (1.0 - taper) * part) * (ends[0] + part * height)
            });
            let sum = slices.sum::<f64>() * height / f64::from(SLICES);
            let pull = root_pull(density, speed, ends, taper);
            let by_hand = density * speed * speed * sum;
            assert!((pull / by_hand - 1.0).abs() < 1e-6, "{taper}: {pull}");
        }
    }
}
