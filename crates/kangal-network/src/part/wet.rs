// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fluid that may boil on its way: what it loses in a pipe, how it speeds up, the heat it
//! takes from a wall, and the most of it that passes a hole.
//!
//! Friction: L. Friedel (1979); R. W. Lockhart and R. C. Martinelli (1949) with the numbers
//! of D. Chisholm; H. Müller-Steinhagen and K. Heck (1986). They are known to some 40 %.
//! Vapour runs ahead of the liquid by the slip with the least energy of motion (S. M. Zivi,
//! 1964). Films: M. M. Shah (1979) where it condenses, Z. Liu and R. H. S. Winterton (1991)
//! where it boils. A hole passes what both phases in balance reach without losses.
//!
//! Pressures of such a circuit are those at the wall: the energy of motion is left out of
//! the heat content, and what a change of the section does to the pressure is a loss
//! coefficient of its own.

use super::{soft_root, Ends};
use kangal_matdata::real::RealState;

/// How the friction of liquid and vapour together is found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TwoPhase {
    #[default]
    Friedel,
    Lockhart,
    /// Müller-Steinhagen and Heck.
    Quick,
}

const GRAVITY: f64 = 9.806_65;

/// The part of a wet stream near all liquid or all vapour over which its film goes over to
/// that of one phase: our own choice.
const NEARLY: [f64; 2] = [0.02, 0.1];

/// A stream in a channel of the hydraulic diameter `d`; `rubs` gives the friction factor by
/// the Reynolds number.
pub(crate) struct Channel<'a> {
    pub d: f64,
    /// kg/s through a square metre.
    pub flux: f64,
    pub rubs: &'a dyn Fn(f64) -> f64,
}

/// Of the volume, times the volume of the liquid over that of the vapour: how much faster
/// the vapour is.
fn slip(s: &RealState) -> (f64, f64) {
    let r = s.edges.liquid.volume / s.edges.vapour.volume;
    (r, r.powf(-1.0 / 3.0))
}

/// Mass that stands in a cubic metre of a pipe, kg.
pub(crate) fn stands(s: &RealState) -> f64 {
    if !s.is_wet() {
        return s.density;
    }
    let (r, slip) = slip(s);
    let x = s.vapour;
    let vapour = x / (x + (1.0 - x) * r * slip);
    vapour / s.edges.vapour.volume + (1.0 - vapour) / s.edges.liquid.volume
}

/// Momentum that goes along, over the square of the mass flow by area, m³/kg.
pub(crate) fn carries(s: &RealState) -> f64 {
    if !s.is_wet() {
        return 1.0 / s.density;
    }
    let (r, slip) = slip(s);
    let (x, y, k) = (s.vapour, 1.0 - s.vapour, r * slip);
    s.edges.vapour.volume * x * (x + y * k) + s.edges.liquid.volume * y * (x / k + y)
}

impl Channel<'_> {
    /// Pressure lost along a metre by one phase alone, Pa/m.
    fn alone(&self, flux: f64, volume: f64, viscosity: f64) -> f64 {
        let reynolds = flux * self.d / viscosity;
        (self.rubs)(reynolds) * flux * flux * volume / (2.0 * self.d)
    }

    /// Pressure lost along a metre, Pa/m.
    pub fn along(&self, s: &RealState, law: TwoPhase) -> f64 {
        /// Below it the loss goes down straight with the flow.
        const STILL: f64 = 1e-3;
        if self.flux < STILL {
            let slow = Channel {
                flux: STILL,
                ..*self
            };
            return slow.along(s, law) * self.flux / STILL;
        }
        if !s.is_wet() {
            return self.alone(self.flux, 1.0 / s.density, s.moves()[0]);
        }
        let [liquid, vapour] = [s.edges.liquid.volume, s.edges.vapour.volume];
        let [thick, thin] = s.both_move().map(|m| m[0]);
        let (x, y, g) = (s.vapour, 1.0 - s.vapour, self.flux);
        let only = [self.alone(g, liquid, thick), self.alone(g, vapour, thin)];
        match law {
            TwoPhase::Friedel => {
                let mean = x * vapour + y * liquid;
                let froude = g * g * mean * mean / (GRAVITY * self.d);
                let tension = s.fluid.tension(s.temperature).max(1e-6);
                let weber = g * g * self.d * mean / tension;
                let e = y * y + x * x * only[1] / only[0];
                let f = x.powf(0.78) * y.powf(0.224);
                let ratio = thin / thick;
                let h = (vapour / liquid).powf(0.91)
                    * ratio.powf(0.19)
                    * (1.0 - ratio).max(0.0).powf(0.7);
                only[0] * (e + 3.24 * f * h / (froude.powf(0.0454) * weber.powf(0.035)))
            }
            TwoPhase::Lockhart => {
                let own = [
                    self.alone(y * g, liquid, thick),
                    self.alone(x * g, vapour, thin),
                ];
                // Each slow or turbulent; between the two the numbers go over.
                let turns = |flux: f64, viscosity: f64| {
                    ((flux * self.d / viscosity - 1500.0) / 1000.0).clamp(0.0, 1.0)
                };
                let (a, b) = (turns(y * g, thick), turns(x * g, thin));
                let c = (1.0 - a) * (5.0 + 7.0 * b) + a * (10.0 + 10.0 * b);
                own[0] + c * (own[0] * own[1]).sqrt() + own[1]
            }
            TwoPhase::Quick => {
                let line = only[0] + 2.0 * (only[1] - only[0]) * x;
                line * y.cbrt() + only[1] * x.powi(3)
            }
        }
    }

    /// The film of one phase, W/(m² K).
    fn single(&self, [viscosity, leads]: [f64; 2], heat: f64, slit: bool) -> f64 {
        let reynolds = self.flux * self.d / viscosity;
        let prandtl = viscosity * heat / leads;
        crate::body::nusselt(reynolds, prandtl, (self.rubs)(reynolds), slit) * leads / self.d
    }

    /// W/(m² K) between the stream and a wall of `wall` K.
    pub fn film(&self, s: &RealState, wall: f64, slit: bool) -> f64 {
        if !s.is_wet() {
            return self.single(s.moves(), s.heat, slit);
        }
        let [liquid, vapour] = s.both_move();
        let wet = self.single(liquid, s.edges.liquid.heat, slit);
        let dry = self.single(vapour, s.edges.vapour.heat, slit);
        let x = s.vapour;
        let begins = (x / NEARLY[0]).min(1.0);
        let ends = ((1.0 - x) / NEARLY[1]).min(1.0);
        let warmer = wall - s.temperature;
        let both = match warmer > 0.0 {
            true => self.boils(s, liquid, warmer),
            false => self.condenses(s, liquid).max(dry),
        };
        let both = wet + begins * (both.max(wet) - wet);
        dry + ends * (both - dry)
    }

    /// All of it as liquid in a turbulent pipe, after F. W. Dittus and L. M. K. Boelter.
    fn as_liquid(&self, s: &RealState, [viscosity, leads]: [f64; 2]) -> (f64, f64, f64) {
        let reynolds = self.flux * self.d / viscosity;
        let prandtl = viscosity * s.edges.liquid.heat / leads;
        let film = 0.023 * reynolds.powf(0.8) * prandtl.powf(0.4) * leads / self.d;
        (film, reynolds, prandtl)
    }

    fn condenses(&self, s: &RealState, liquid: [f64; 2]) -> f64 {
        let (x, y) = (s.vapour, 1.0 - s.vapour);
        let reduced = s.pressure / s.fluid.critical()[1];
        let (film, ..) = self.as_liquid(s, liquid);
        shah(film, x, y, reduced)
    }

    fn boils(&self, s: &RealState, liquid: [f64; 2], warmer: f64) -> f64 {
        let lighter = s.edges.vapour.volume / s.edges.liquid.volume;
        let (film, reynolds, prandtl) = self.as_liquid(s, liquid);
        let reduced = s.pressure / s.fluid.critical()[1];
        let bubbles = cooper(warmer, reduced, s.fluid.molar_mass());
        let faster = (1.0 + s.vapour * prandtl * (lighter - 1.0)).powf(0.35);
        let fewer = 1.0 / (1.0 + 0.055 * faster.powf(0.1) * reynolds.powf(0.16));
        (faster * film).hypot(fewer * bubbles)
    }
}

fn shah(film: f64, x: f64, y: f64, reduced: f64) -> f64 {
    film * (y.powf(0.8) + 3.8 * x.powf(0.76) * y.powf(0.04) / reduced.powf(0.38))
}

/// Bubbles on a wall `warmer` K than the boiling point with grains of 1 µm (M. G. Cooper,
/// 1984), W/(m² K).
fn cooper(warmer: f64, reduced: f64, molar: f64) -> f64 {
    let base = 55.0 * reduced.powf(0.12) * (-reduced.log10()).powf(-0.55) / molar.sqrt();
    (base * warmer.powf(0.67)).powf(1.0 / 0.33)
}

/// What pushes back at the end of a pipe, Pa: the pressure there and the momentum that
/// leaves. A flow at the speed of sound does not feel a lower pressure any more; the volume
/// beyond that of the liquid goes with one over the pressure, so the least of both together
/// is known. Says too whether it is choked.
pub(crate) fn pushes_back(end: &RealState, flux: f64) -> (f64, bool) {
    let p = end.pressure;
    let liquid = end.edges.liquid.volume.min(1.0 / end.density);
    let gives = (carries(end) - liquid).max(0.0) * p;
    let least = flux * gives.sqrt();
    let square = flux * flux;
    match p < least {
        true => (square * liquid + 2.0 * least, true),
        false => (p + square * (liquid + gives / p), false),
    }
}

/// The jet of a hole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Jet {
    /// kg/s through a square metre.
    pub flux: f64,
    /// Pa where it is narrowest.
    pub pressure: f64,
    /// Without losses, m/s.
    pub speed: f64,
    pub choked: bool,
}

/// From `s`, which rests, to the pressure `low`, both phases in balance and equally fast.
fn at_pressure(s: &RealState, p: f64) -> (f64, f64) {
    let there = s.fluid.at_entropy(p, s.entropy);
    let speed = (2.0 * (s.enthalpy - there.enthalpy).max(0.0)).sqrt();
    (there.density * speed, speed)
}

pub(crate) fn jet(s: &RealState, low: f64) -> Jet {
    let told = |pressure: f64, choked: bool| {
        let (flux, speed) = at_pressure(s, pressure);
        Jet {
            flux,
            pressure,
            speed,
            choked,
        }
    };
    // Rising to lower pressures: the largest flow is not reached yet.
    let above = low + 1e-3 * (s.pressure - low);
    if at_pressure(s, low).0 >= at_pressure(s, above).0 {
        return told(low, false);
    }
    // The golden section; the flow has one top.
    const PART: f64 = 0.618_033_988_749_895;
    let (mut a, mut b) = (low, s.pressure);
    let mut u = b - PART * (b - a);
    let mut v = a + PART * (b - a);
    let (mut fu, mut fv) = (at_pressure(s, u).0, at_pressure(s, v).0);
    while b - a > 1e-6 * s.pressure {
        if fu > fv {
            (b, v, fv) = (v, u, fu);
            u = b - PART * (b - a);
            fu = at_pressure(s, u).0;
        } else {
            (a, u, fu) = (u, v, fv);
            v = a + PART * (b - a);
            fv = at_pressure(s, v).0;
        }
    }
    told(0.5 * (a + b), true)
}

/// Pascals below which the flow through a hole grows straight.
const STILL: f64 = 10.0;

/// kg/s through a square metre between the two ends, with its sign. `quick`: a liquid is
/// through before it finds time to boil, as in a short hole.
pub(crate) fn per_area(at: &Ends, quick: bool) -> f64 {
    let (high, low) = at.downhill();
    let Some(real) = at.of[high].real() else {
        return 0.0;
    };
    let s = &real.at;
    let falls = s.pressure - at.p[low];
    let straight = (2.0 * s.density).sqrt() * soft_root(falls, STILL);
    // Over the flow of a fluid that keeps its density.
    let part = |falls: f64| {
        let plain = (2.0 * s.density * falls).sqrt();
        jet(s, s.pressure - falls).flux / plain
    };
    // For a small fall the difference is found from a larger one.
    let small = 1e-3 * s.pressure;
    let thins = match falls < small {
        true => 1.0 - (1.0 - part(small)) * (falls / small).max(0.0),
        false => part(falls),
    };
    // From a tenth of vapour on it is in balance: our own choice.
    let boils = match quick {
        true => (s.vapour / 0.1).min(1.0),
        false => 1.0,
    };
    let size = straight * (1.0 + boils * (thins - 1.0));
    if high == 0 {
        size
    } else {
        -size
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::friction::factor;
    use kangal_matdata::real::RealFluid;

    fn near(found: f64, known: f64, part: f64) {
        assert!(
            (found - known).abs() <= part * known.abs(),
            "{found} instead of {known}"
        );
    }

    /// From 1 MPa: boiling water, half vapour, dry steam, and steam of 300 °C.
    #[test]
    fn the_largest_flow_of_a_nozzle() {
        let water = RealFluid::Water;
        for (s, flux, pressure) in [
            (water.boiling(1e6, 0.0), 6441.23, 0.890_65e6),
            (water.boiling(1e6, 0.5), 1972.28, 0.594_72e6),
            (water.boiling(1e6, 1.0), 1443.96, 0.576_65e6),
            (water.at_temperature(1e6, 573.15), 1314.28, 0.544_75e6),
        ] {
            let found = jet(&s, 1e5);
            near(found.flux, flux, 1e-5);
            near(found.pressure, pressure, 1e-3);
            assert!(found.choked);
            assert!(!jet(&s, 0.95e6).choked);
        }
    }

    /// Cold water follows Bernoulli; a hole too short for boiling passes more.
    #[test]
    fn a_hole_for_water() {
        let at = |t: f64, low: f64| {
            let of = |p: f64| {
                crate::Substance::Real(crate::Real {
                    at: RealFluid::Water.at_temperature(p, t),
                })
            };
            Ends {
                of: [of(5e5), of(low)],
                p: [5e5, low],
                t: [t; 2],
            }
        };
        let cold = at(293.15, 3e5);
        let known = (2.0f64 * 998.4 * 2e5).sqrt();
        near(per_area(&cold, false), known, 1e-3);
        near(per_area(&cold, true), known, 1e-3);
        let hot = at(420.0, 1e5);
        assert!(per_area(&hot, true) > 1.5 * per_area(&hot, false));
        // No step where the way to find it changes.
        let [a, b] = [499.4999e3, 499.5001e3].map(|low| per_area(&at(420.0, low), false));
        near(a, b, 1e-3);
    }

    /// 0.6 kg/s with a tenth of vapour in 50 mm, by the three laws: 734.1, 791.4 and, with
    /// friction factors of its own, 716.5 Pa/m for 915 and 2.67 kg/m³ and 180 and 14 µPa s.
    #[test]
    fn friction_of_two_phases() {
        let water = RealFluid::Water;
        // Steam and water of these densities boil near 0.5 MPa.
        let s = water.boiling(5.0e5, 0.1);
        near(1.0 / s.edges.liquid.volume, 915.0, 2e-3);
        near(1.0 / s.edges.vapour.volume, 2.67, 1e-2);
        let rubs = |re: f64| factor(re, 0.0, 64.0);
        let c = Channel {
            d: 0.05,
            flux: 0.6 / (std::f64::consts::PI * 0.05 * 0.05 / 4.0),
            rubs: &rubs,
        };
        near(c.along(&s, TwoPhase::Friedel), 734.1, 0.02);
        near(c.along(&s, TwoPhase::Quick), 791.4, 0.02);
        near(c.along(&s, TwoPhase::Lockhart), 716.5, 0.04);
        // To one phase at both ends of boiling.
        for (x, side) in [(1e-9, 0.0), (1.0 - 1e-9, 1.0)] {
            let [a, b] = [x, side].map(|x| c.along(&water.boiling(5e5, x), TwoPhase::Quick));
            near(a, b, 5e-3);
        }
    }

    /// Condensing 0.4 vapour at a twentieth of the critical pressure: 2561.3 W/(m² K);
    /// bubbles as in the boiling film of 4747.7 W/(m² K).
    #[test]
    fn known_films() {
        let area = std::f64::consts::PI * 0.3 * 0.3 / 4.0;
        let film = |mu: f64, k: f64| {
            0.023 * (0.3 / area / mu).powf(0.8) * (2300.0 * mu / k).powf(0.4) * k / 0.3
        };
        near(shah(film(1e-5, 0.6), 0.4, 0.6, 0.05), 2561.26, 1e-5);
        let (mu, k) = (156e-6, 0.086);
        let (re, pr) = (0.3 / area / mu, 2300.0 * mu / k);
        let faster = (1.0 + 0.4 * pr * (567.0 / 18.09 - 1.0)).powf(0.35);
        let fewer = 1.0 / (1.0 + 0.055 * faster.powf(0.1) * re.powf(0.16));
        let both = (faster * film(mu, k)).hypot(fewer * cooper(7.0, 1.0 / 22.0, 44.02));
        near(both, 4747.75, 1e-5);
    }

    /// The film has no step where the last drop goes or the first bubble comes.
    #[test]
    fn films_meet_those_of_one_phase() {
        let rubs = |re: f64| factor(re, 0.0, 64.0);
        let c = Channel {
            d: 0.01,
            flux: 300.0,
            rubs: &rubs,
        };
        let cold = RealFluid::R134a;
        for wall in [270.0, 290.0] {
            let film = |x: f64| c.film(&cold.boiling(3.727e5, x), wall, false);
            near(film(1e-7), film(0.0), 1e-3);
            near(film(1.0 - 1e-7), film(1.0), 1e-3);
            assert!(film(0.3) > 2.0 * film(0.0));
        }
    }
}
