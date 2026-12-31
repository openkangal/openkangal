// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat pipes (docs/design/cooling-items.md, "Heat pipes"): two ways through
//! wall and wick, and four things that end what the pipe can carry.

use std::f64::consts::{PI, TAU};

const GRAVITY: f64 = 9.81;
/// The bubbles boiling in a wick starts from, m.
const FIRST_BUBBLE: f64 = 2.54e-7;

/// What is inside, at the temperature of the core.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PipeFluid {
    /// K.
    pub temperature: f64,
    /// N/m.
    pub surface_tension: f64,
    /// kg/m³.
    pub liquid_density: f64,
    pub vapour_density: f64,
    /// Pa·s.
    pub liquid_viscosity: f64,
    pub vapour_viscosity: f64,
    /// J/kg.
    pub latent: f64,
    /// Pa.
    pub pressure: f64,
}

/// Grains of metal full of liquid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wick {
    /// m.
    pub grain: f64,
    /// The share that is open.
    pub open: f64,
    /// W/(m·K) of the wet wick.
    pub conductivity: f64,
}

/// A round pipe, m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeatPipe {
    pub outside: f64,
    /// Radii inside the wall, and of the vapour.
    pub inside: f64,
    pub vapour: f64,
    /// Heated, between, cooled.
    pub lengths: [f64; 3],
    /// Of the wall, W/(m·K).
    pub wall: f64,
    pub wick: Wick,
}

/// The heat, W, at which each ends it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// The wick draws no more liquid back.
    pub wick: f64,
    /// The vapour goes as fast as sound.
    pub sound: f64,
    /// The vapour tears liquid out of the wick.
    pub torn_off: f64,
    /// Bubbles in the wick keep the liquid away.
    pub boiling: f64,
}

impl Limits {
    pub fn least(&self) -> f64 {
        let all = [self.sound, self.torn_off, self.boiling];
        all.into_iter().fold(self.wick, f64::min)
    }
}

/// Of a wick whose metal hangs together, as sintered: the upper bound.
/// `open`: the open share; W/(m·K) of metal and liquid.
pub fn hanging_wick(open: f64, metal: f64, liquid: f64) -> f64 {
    let x = liquid / metal;
    metal * (2.0 + x - 2.0 * open * (1.0 - x)) / (2.0 + x + open * (1.0 - x))
}

/// Of one whose grains only touch: the lower bound.
pub fn touching_wick(open: f64, metal: f64, liquid: f64) -> f64 {
    let full = (1.0 - open) * (liquid - metal);
    let both = 2.0 * liquid + metal;
    liquid * (both - 2.0 * full) / (both + full)
}

impl HeatPipe {
    /// K/W from the heated to the cooled outside.
    pub fn resistance(&self) -> f64 {
        let ring = |out: f64, within: f64, k: f64, l: f64| (out / within).ln() / (TAU * k * l);
        let [heated, _, cooled] = self.lengths;
        let one = |l: f64| {
            ring(self.outside, self.inside, self.wall, l)
                + ring(self.inside, self.vapour, self.wick.conductivity, l)
        };
        one(heated) + one(cooled)
    }

    /// With the heated end `rise` m above the cooled one.
    pub fn limits(&self, f: &PipeFluid, rise: f64) -> Limits {
        let Wick {
            grain,
            open,
            conductivity,
        } = self.wick;
        let pore = 0.21 * grain;
        let lets_through = grain * grain * open.powi(3) / (150.0 * (1.0 - open).powi(2));
        let [heated, between, cooled] = self.lengths;
        let way = 0.5 * heated + between + 0.5 * cooled;
        let vapour = PI * self.vapour * self.vapour;
        let wick = PI * self.inside * self.inside - vapour;
        let draws = 2.0 * f.surface_tension / pore - f.liquid_density * GRAVITY * rise;
        let holds = way / f.latent
            * (f.liquid_viscosity / (lets_through * f.liquid_density * wick)
                + 8.0 * f.vapour_viscosity / (f.vapour_density * PI * self.vapour.powi(4)));
        Limits {
            wick: draws / holds,
            sound: 0.474 * vapour * f.latent * (f.vapour_density * f.pressure).sqrt(),
            torn_off: vapour
                * f.latent
                * (f.surface_tension * f.vapour_density / (2.0 * pore)).sqrt(),
            boiling: TAU * heated * conductivity * f.temperature
                / (f.latent * f.vapour_density * (self.inside / self.vapour).ln())
                * 2.0
                * f.surface_tension
                * (1.0 / FIRST_BUBBLE - 1.0 / pore),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::near;

    const WATER_60: PipeFluid = PipeFluid {
        temperature: 333.15,
        surface_tension: 0.0662,
        liquid_density: 983.0,
        vapour_density: 0.1304,
        liquid_viscosity: 4.66e-4,
        vapour_viscosity: 1.11e-5,
        latent: 2.358e6,
        pressure: 0.1304 * 461.5 * 333.15,
    };

    #[test]
    fn a_copper_pipe_with_water() {
        let low = touching_wick(0.4, 390.0, 0.654);
        near(low, 3.560, 2e-4);
        near(hanging_wick(0.4, 390.0, 0.654), 195.409, 1e-5);
        let pipe = HeatPipe {
            outside: 3e-3,
            inside: 2.7e-3,
            vapour: 2.1e-3,
            lengths: [0.04, 0.08, 0.04],
            wall: 390.0,
            wick: Wick {
                grain: 1e-4,
                open: 0.4,
                conductivity: low,
            },
        };
        near(pipe.resistance(), 0.563_858, 2e-5);
        let level = pipe.limits(&WATER_60, 0.0);
        near(level.wick, 27.953, 1e-4);
        near(level.sound, 791.8, 1e-4);
        near(level.torn_off, 468.4, 2e-4);
        near(level.boiling, 1986.6, 1e-4);
        assert_eq!(level.least(), level.wick);
        near(pipe.limits(&WATER_60, 0.16).wick, 21.113, 1e-4);
    }
}
