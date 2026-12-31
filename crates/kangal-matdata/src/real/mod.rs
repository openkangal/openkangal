// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fluids that boil: water with its steam, and a refrigerant. A state is found from its
//! pressure and its heat content, because beside the boiling line pressure and temperature
//! say too little: they are the same from the first bubble to the last drop.
//!
//! SI units throughout: Pa absolute, K, J/kg, kg/m³, Pa s, W/(m K), N/m. The heat content of
//! water is counted from its triple point, that of a refrigerant from 200 kJ/kg at 0 °C.
//!
//! Near the critical point values change too wildly for these formulas; such a state is
//! answered with [`RealState::inside`] false, as one that is too hot, too cold or under too
//! much pressure is. What it says then only leads a search back.

mod cold;
#[cfg(test)]
mod tests;
mod water;
mod water_numbers;

/// The fluids there are formulas for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RealFluid {
    /// IAPWS-IF97, without the region round the critical point and above 800 °C.
    Water,
    /// 1,1,1,2-tetrafluoroethane.
    R134a,
}

/// One phase at a state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phase {
    pub temperature: f64,
    /// m³/kg.
    pub volume: f64,
    /// J/kg.
    pub enthalpy: f64,
    /// J/(kg K).
    pub entropy: f64,
    /// Heat capacity at constant pressure, J/(kg K).
    pub heat: f64,
}

/// Where the liquid ends and the vapour begins at one pressure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edges {
    pub liquid: Phase,
    pub vapour: Phase,
    /// The fluid boils from one to the other; false far above the pressure up to which it
    /// does, where there is only a gap between the formulas.
    pub boils: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RealState {
    pub fluid: RealFluid,
    pub pressure: f64,
    pub temperature: f64,
    pub enthalpy: f64,
    pub entropy: f64,
    pub density: f64,
    /// Heat capacity at constant pressure; of a boiling fluid that of its liquid.
    pub heat: f64,
    /// The part of the mass that is vapour: 0 liquid, 1 vapour, between them it boils.
    pub vapour: f64,
    pub edges: Edges,
    /// Within what the formulas hold for.
    pub inside: bool,
}

/// What a state is looked up by beside its pressure.
#[derive(Clone, Copy, Debug)]
pub(crate) enum By {
    Enthalpy(f64),
    Entropy(f64),
    Temperature(f64),
}

impl By {
    /// The value and what `phase` has of it.
    fn pair(self, phase: &Phase) -> (f64, f64) {
        match self {
            By::Enthalpy(h) => (h, phase.enthalpy),
            By::Entropy(s) => (s, phase.entropy),
            By::Temperature(t) => (t, phase.temperature),
        }
    }

    /// Kelvins `phase` is too cold by, nearly.
    fn missing(self, phase: &Phase) -> f64 {
        let (wanted, has) = self.pair(phase);
        match self {
            By::Enthalpy(_) => (wanted - has) / phase.heat,
            By::Entropy(_) => (wanted - has) * phase.temperature / phase.heat,
            By::Temperature(_) => wanted - has,
        }
    }
}

impl Phase {
    /// Between two phases, `x` of the second; no phase of its own.
    fn mixed(a: &Phase, b: &Phase, x: f64) -> Phase {
        let at = |a: f64, b: f64| a + x * (b - a);
        Phase {
            temperature: at(a.temperature, b.temperature),
            volume: at(a.volume, b.volume),
            enthalpy: at(a.enthalpy, b.enthalpy),
            entropy: at(a.entropy, b.entropy),
            heat: at(a.heat, b.heat),
        }
    }

    /// `kelvin` past the end of the formulas, with the heat capacity it has there.
    fn beyond(&self, kelvin: f64) -> Phase {
        Phase {
            temperature: (self.temperature + kelvin).max(1.0),
            enthalpy: self.enthalpy + self.heat * kelvin,
            entropy: self.entropy + self.heat * kelvin / self.temperature,
            ..*self
        }
    }
}

impl RealFluid {
    /// The lowest and the highest pressure the formulas are for, Pa.
    pub fn pressures(self) -> [f64; 2] {
        match self {
            RealFluid::Water => water::PRESSURES,
            RealFluid::R134a => cold::pressures(),
        }
    }

    /// The lowest and the highest temperature, K.
    pub fn temperatures(self) -> [f64; 2] {
        match self {
            RealFluid::Water => water::TEMPERATURES,
            RealFluid::R134a => cold::TEMPERATURES,
        }
    }

    /// K and Pa at the critical point.
    pub fn critical(self) -> [f64; 2] {
        match self {
            RealFluid::Water => [647.096, 22.064e6],
            RealFluid::R134a => [374.21, 4.059_28e6],
        }
    }

    /// g/mol.
    pub fn molar_mass(self) -> f64 {
        match self {
            RealFluid::Water => 18.015_268,
            RealFluid::R134a => 102.032,
        }
    }

    /// Both ends of boiling at `p`; at the nearest pressure the formulas are for.
    pub fn edges(self, p: f64) -> Edges {
        let [least, most] = self.pressures();
        let p = p.clamp(least, most);
        match self {
            RealFluid::Water => water::edges(p),
            RealFluid::R134a => cold::edges(p),
        }
    }

    /// The pressure it boils at `t` K, Pa.
    pub fn boils_under(self, t: f64) -> Option<f64> {
        match self {
            RealFluid::Water => water::boils_under(t),
            RealFluid::R134a => cold::boils_under(t),
        }
    }

    pub fn at_enthalpy(self, p: f64, h: f64) -> RealState {
        self.state(p, By::Enthalpy(h))
    }

    pub fn at_entropy(self, p: f64, s: f64) -> RealState {
        self.state(p, By::Entropy(s))
    }

    /// At a pressure and a temperature; just at the boiling point the liquid.
    pub fn at_temperature(self, p: f64, t: f64) -> RealState {
        self.state(p, By::Temperature(t))
    }

    /// Where it boils under `p`, `x` of its mass vapour.
    pub fn boiling(self, p: f64, x: f64) -> RealState {
        let edges = self.edges(p);
        let x = x.clamp(0.0, 1.0);
        let phase = Phase::mixed(&edges.liquid, &edges.vapour, x);
        let sound = edges.boils && self.knows(p);
        self.told(p, &phase, x, edges, sound)
    }

    fn knows(self, p: f64) -> bool {
        let [least, most] = self.pressures();
        (least..=most).contains(&p)
    }

    fn told(self, p: f64, phase: &Phase, vapour: f64, edges: Edges, inside: bool) -> RealState {
        let wet = vapour > 0.0 && vapour < 1.0;
        RealState {
            fluid: self,
            pressure: p,
            temperature: phase.temperature,
            enthalpy: phase.enthalpy,
            entropy: phase.entropy,
            density: 1.0 / phase.volume,
            heat: if wet { edges.liquid.heat } else { phase.heat },
            vapour,
            edges,
            inside,
        }
    }

    fn state(self, asked: f64, by: By) -> RealState {
        let [least, most] = self.pressures();
        let p = asked.clamp(least, most);
        let edges = self.edges(p);
        let (wanted, begins) = by.pair(&edges.liquid);
        let (_, ends) = by.pair(&edges.vapour);
        let mut inside = p == asked;
        let (mut phase, vapour) = if wanted <= begins {
            let (phase, sound) = self.one_phase(p, by, &edges.liquid, true);
            inside &= sound;
            (phase, 0.0)
        } else if wanted < ends {
            let x = (wanted - begins) / (ends - begins);
            inside &= edges.boils;
            (Phase::mixed(&edges.liquid, &edges.vapour, x), x)
        } else {
            let (phase, sound) = self.one_phase(p, by, &edges.vapour, false);
            inside &= sound;
            (phase, 1.0)
        };
        if asked < p {
            // Thin vapour goes on thinning, so that a search feels its way back.
            phase.volume *= p / asked.max(1.0);
        }
        let mut out = self.told(asked, &phase, vapour, edges, inside);
        if let By::Enthalpy(h) = by {
            out.enthalpy = h;
        }
        out
    }

    /// The liquid or the vapour that starts at `edge`; and whether the formulas reach there.
    fn one_phase(self, p: f64, by: By, edge: &Phase, liquid: bool) -> (Phase, bool) {
        if by.pair(edge).0 == by.pair(edge).1 {
            return (*edge, true);
        }
        let [least, most] = self.temperatures();
        let [low, high] = match liquid {
            true => [least.min(edge.temperature), edge.temperature],
            false => [edge.temperature, most.max(edge.temperature)],
        };
        let mut near = *edge;
        let mut t = edge.temperature;
        for _ in 0..60 {
            let step = by.missing(&near).clamp(-60.0, 60.0);
            let next = (t + step).clamp(low, high);
            let stuck = next == t && step.abs() > 1e-7 * t;
            if stuck {
                let past = by.missing(&near);
                let out = if next == low { past < 0.0 } else { past > 0.0 };
                return (near.beyond(past), !out);
            }
            let still = (next - t).abs() <= 1e-9 * t;
            near = match self {
                RealFluid::Water => water::phase(p, next, liquid),
                RealFluid::R134a => cold::phase(p, next, &near),
            };
            t = next;
            if still {
                break;
            }
        }
        (near, true)
    }

    /// Viscosity, Pa s, and conduction of heat, W/(m K), of one phase.
    fn moves(self, phase: &Phase, liquid: bool) -> [f64; 2] {
        match self {
            RealFluid::Water => water::moves(phase),
            RealFluid::R134a => cold::moves(phase, liquid),
        }
    }

    /// Strength of the surface between liquid and vapour at `t` K, N/m.
    pub fn tension(self, t: f64) -> f64 {
        match self {
            RealFluid::Water => water::tension(t),
            RealFluid::R134a => cold::tension(t),
        }
    }
}

impl RealState {
    /// Does it hold liquid and vapour at once?
    pub fn is_wet(&self) -> bool {
        self.vapour > 0.0 && self.vapour < 1.0
    }

    /// Viscosity, Pa s, and conduction of heat, W/(m K), of the liquid and of the vapour
    /// that boil here.
    pub fn both_move(&self) -> [[f64; 2]; 2] {
        [
            self.fluid.moves(&self.edges.liquid, true),
            self.fluid.moves(&self.edges.vapour, false),
        ]
    }

    /// The same of the state itself; of a mixture both as one fluid, by the parts of the
    /// mass.
    pub fn moves(&self) -> [f64; 2] {
        if self.is_wet() {
            let [liquid, vapour] = self.both_move();
            let x = self.vapour;
            return [
                1.0 / (x / vapour[0] + (1.0 - x) / liquid[0]),
                x * vapour[1] + (1.0 - x) * liquid[1],
            ];
        }
        let own = Phase {
            temperature: self.temperature,
            volume: 1.0 / self.density,
            enthalpy: self.enthalpy,
            entropy: self.entropy,
            heat: self.heat,
        };
        self.fluid.moves(&own, self.vapour <= 0.0)
    }

    /// Kelvins above the temperature at which it boils under its pressure; below zero for a
    /// colder liquid.
    pub fn above_boiling(&self) -> f64 {
        let edge = match self.vapour <= 0.0 {
            true => &self.edges.liquid,
            false => &self.edges.vapour,
        };
        self.temperature - edge.temperature
    }

    /// Heat a kilogram gives up to condense, J/kg.
    pub fn latent(&self) -> f64 {
        self.edges.vapour.enthalpy - self.edges.liquid.enthalpy
    }
}
