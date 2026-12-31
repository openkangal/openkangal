// SPDX-License-Identifier: AGPL-3.0-or-later
//! From the gap over the blade tips of the running wheel to the one to make
//! it with (docs/design/bladed-wheel.md section 6): the wheel grows by its
//! heat and by the spin, the housing by its heat.
//!
//! The growth by the spin is that of a disc of even thickness with a hole
//! (S. Timoshenko, *Strength of Materials*, part II, rotating discs). The
//! blades pull a little more and a disc that thins outwards gives less, so
//! it is an estimate; an analysis of the wheel says it exactly.
//!
//! [`Running::whole`]: all dimensions are those of the running wheel, and the
//! parts are made with the cold ones. How the blades untwist is left out: it
//! needs an analysis.

use crate::spec::WheelSpec;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// The temperature parts are made and measured at, K.
pub const WORKSHOP: f64 = 293.15;

/// What a metal does when it is heated and spun.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Metal {
    /// Mean expansion from the workshop to the running temperature, 1e-6/K.
    pub expansion: f64,
    /// Young's modulus when hot, GPa.
    pub modulus: f64,
    /// kg/m³.
    pub density: f64,
}

/// Poisson's ratio: 0.3 to 0.33 for the metals wheels are made of.
const POISSON: f64 = 0.3;

impl Metal {
    /// Round figures of a wrought aluminium alloy at some 400 K.
    pub const ALUMINIUM: Metal = Metal {
        expansion: 24.0,
        modulus: 67.0,
        density: 2800.0,
    };
    /// Round figures of a cast nickel alloy at some 1000 K.
    pub const NICKEL: Metal = Metal {
        expansion: 15.0,
        modulus: 160.0,
        density: 8000.0,
    };
}

/// The running state the gap is wanted in.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Running {
    /// The gap wanted, mm.
    pub gap: f64,
    /// Revolutions per minute.
    pub speed: f64,
    /// Mean temperatures of the wheel and of the housing around it, K.
    pub wheel_temperature: f64,
    pub housing_temperature: f64,
    pub wheel: Metal,
    /// Expansion of the housing, 1e-6/K.
    pub housing_expansion: f64,
    /// The dimensions of the wheel, too, are those of this state.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
}

/// What becomes of the gap, all in mm on the radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub by_heat: f64,
    pub by_spin: f64,
    pub housing: f64,
    /// The gap to make the wheel with.
    pub cold: f64,
}

impl Running {
    /// The gap of a wheel of these diameters (tip and bore, mm).
    pub fn gap(&self, tip: f64, bore: f64) -> Gap {
        let grown = |expansion: f64, t: f64| expansion * 1e-6 * (t - WORKSHOP) * tip / 2.0;
        let by_heat = grown(self.wheel.expansion, self.wheel_temperature);
        let housing = grown(self.housing_expansion, self.housing_temperature);
        let by_spin = self.wheel.spin_growth(self.speed, tip, bore);
        Gap {
            by_heat,
            by_spin,
            housing,
            cold: self.gap + by_heat + by_spin - housing,
        }
    }
}

/// A length made at the workshop's temperature over the hot one.
fn cold(expansion: f64, temperature: f64) -> f64 {
    1.0 / (1.0 + expansion * 1e-6 * (temperature - WORKSHOP))
}

impl Running {
    /// The dimensions to make the wheel with, its running ones being `spec`:
    /// the radii shrink by heat and spin, the other lengths by the heat.
    pub fn wheel_made(&self, spec: &WheelSpec) -> WheelSpec {
        if !self.whole {
            return spec.clone();
        }
        let tip = spec.front_tip.max(spec.back_tip);
        let spun = self.wheel.spin_growth(self.speed, tip, spec.bore) / (0.5 * tip);
        let heat = cold(self.wheel.expansion, self.wheel_temperature);
        spec.scaled(heat * (1.0 - spun), heat)
    }

    /// The same for the housing around it.
    pub fn housing_made(&self, spec: &WheelSpec) -> WheelSpec {
        if !self.whole {
            return spec.clone();
        }
        let heat = cold(self.housing_expansion, self.housing_temperature);
        spec.scaled(heat, heat)
    }
}

impl WheelSpec {
    /// The wheel with its diameters and its other lengths scaled.
    fn scaled(&self, radii: f64, lengths: f64) -> WheelSpec {
        WheelSpec {
            front_hub: self.front_hub * radii,
            front_tip: self.front_tip * radii,
            back_hub: self.back_hub * radii,
            back_tip: self.back_tip * radii,
            bore: self.bore * radii,
            width: self.width * lengths,
            length: self.length * lengths,
            chords: self.chords.map(|c| c * lengths),
            thickness: self.thickness.map(|t| t * lengths),
            fillet: self.fillet * lengths,
            clearance: self.clearance * lengths,
            ring: self.ring * lengths,
            disc: self.disc * lengths,
            boss: self.boss * lengths,
            ..self.clone()
        }
    }
}

impl Metal {
    /// How much the radius of a disc grows by the spin, mm.
    fn spin_growth(&self, speed: f64, tip: f64, bore: f64) -> f64 {
        let omega = speed * PI / 30.0;
        let [b, a] = [tip, bore].map(|d| d / 2000.0);
        let shape = (3.0 + POISSON) * a * a + (1.0 - POISSON) * b * b;
        1000.0 * self.density * omega * omega * b * shape / (4.0 * self.modulus * 1e9)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6 * b.abs().max(1e-3), "{a} {b}");
    }

    /// A wheel of 66 mm at 105 000 rpm, by hand: 10 996 rad/s, tip speed
    /// 362.9 m/s.
    #[test]
    fn a_turbine_wheel_grows_by_heat_and_spin() {
        let running = Running {
            gap: 0.15,
            speed: 105_000.0,
            wheel_temperature: 893.15,
            housing_temperature: 793.15,
            wheel: Metal::NICKEL,
            housing_expansion: 17.0,
            whole: false,
        };
        let g = running.gap(66.0, 0.0);
        println!("{g:?}");
        near(g.by_heat, 33.0 * 15e-6 * 600.0);
        near(g.housing, 33.0 * 17e-6 * 500.0);
        // (1 - nu) rho u^2 b / 4E for a disc without a hole.
        let u = 105_000.0 * PI / 30.0 * 0.033;
        near(g.by_spin, 0.7 * 8000.0 * u * u * 33.0 / (4.0 * 160e9));
        near(g.cold, 0.15 + g.by_heat + g.by_spin - g.housing);
        // The bore lets the disc grow more.
        assert!(running.gap(66.0, 20.0).by_spin > g.by_spin);
    }

    #[test]
    fn a_cold_wheel_at_rest_keeps_its_gap() {
        let still = Running {
            gap: 0.3,
            speed: 0.0,
            wheel_temperature: WORKSHOP,
            housing_temperature: WORKSHOP,
            wheel: Metal::ALUMINIUM,
            housing_expansion: 24.0,
            whole: false,
        };
        near(still.gap(66.0, 6.0).cold, 0.3);
    }

    /// Hot, the cold parts have the gap wanted between them.
    #[test]
    fn the_cold_parts_fit_when_they_run() {
        use crate::spec::WheelKind;
        for (kind, speed, wheel, housing) in [
            (WheelKind::AxialTurbine, 105_000.0, 893.15, 793.15),
            (WheelKind::AxialFan, 3000.0, 313.15, 303.15),
        ] {
            let spec = WheelSpec::preset(kind);
            let running = Running {
                gap: spec.clearance,
                speed,
                wheel_temperature: wheel,
                housing_temperature: housing,
                wheel: Metal::NICKEL,
                housing_expansion: 17.0,
                whole: true,
            };
            let made = running.wheel_made(&spec);
            let shell = running.housing_made(&spec);
            let radius = |s: &WheelSpec| 0.5 * s.back_tip;
            let apart = radius(&shell) - (radius(&made) - made.clearance);
            let gap = running.gap(spec.back_tip, spec.bore);
            println!("{kind:?}: {:.4} mm apart when made, {gap:?}", apart);
            // The growths of the gap are those of the hot radius: the square
            // of a per cent apart.
            assert!((apart - gap.cold).abs() < 2e-4 * radius(&spec));
            // Heated again it is the wheel drawn.
            let grown = 1.0 + 15e-6 * (wheel - WORKSHOP);
            near(made.length * grown, spec.length);
            assert!(made.back_tip < spec.back_tip);
        }
    }
}
