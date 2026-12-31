// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pipe, a duct or a gap: a channel with friction, bends and fittings, a
//! rise, the inertia of what is in it and, if wanted, heat through its wall.
//!
//! A liquid loses the friction factor of Churchill times length over
//! diameter, and the loss coefficients of its fittings, of its dynamic
//! pressure. A gas also thins and speeds up on its way: the flow without
//! heat in a channel of even section (Fanno; Shapiro, *The Dynamics and
//! Thermodynamics of Compressible Fluid Flow*, chapter 6), written for total
//! pressures, up to the speed of sound at its end.

use super::wet::{self, Channel, TwoPhase};
use super::{below_zero, not_above_zero, Ends, Through, BAR};
use crate::friction::factor;
use crate::model::GRAVITY;
use crate::real::Real;
use std::f64::consts::PI;

/// Fittings lose more when the flow is slow: their coefficient grows by
/// this over the Reynolds number (the way of W. B. Hooper, *The two-K method
/// predicts head losses in pipe fittings*, Chemical Engineering, 24 August
/// 1981, with one round number for all of them).
const SLOW_FITTINGS: f64 = 500.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    pub length: f64,
    /// Four times the area over the wetted edge, m.
    pub diameter: f64,
    /// m², of all of it when several run side by side.
    pub area: f64,
    /// Height of the grains of the wall, m.
    pub roughness: f64,
    /// Loss coefficient of bends, fittings, inlet and outlet together.
    pub loss: f64,
    /// How much higher the second end lies, m.
    pub rise: f64,
    pub wall: Option<Wall>,
    /// A slit instead of a tube: it matters for laminar flow.
    pub slit: bool,
    /// How the friction of a fluid that boils is found.
    pub both: TwoPhase,
}

/// Heat through the wall to surroundings of one temperature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall {
    /// From the fluid to the surroundings, W/(m² K), on the inner surface.
    pub transfer: f64,
    /// K.
    pub outside: f64,
}

impl Passage {
    /// A round tube.
    pub fn tube(length: f64, diameter: f64) -> Passage {
        Passage {
            length,
            diameter,
            area: PI * diameter * diameter / 4.0,
            roughness: 0.0,
            loss: 0.0,
            rise: 0.0,
            wall: None,
            slit: false,
            both: TwoPhase::default(),
        }
    }

    /// The gap between a round part of `diameter` and its bore, wide
    /// `clearance` on every side.
    pub fn gap(length: f64, diameter: f64, clearance: f64) -> Passage {
        Passage {
            diameter: 2.0 * clearance,
            area: PI * diameter * clearance,
            // Into the gap and out of it.
            loss: 1.5,
            slit: true,
            ..Passage::tube(length, diameter)
        }
    }

    /// A bend, a valve body or another fitting without a length of its own.
    pub fn fitting(diameter: f64, loss: f64) -> Passage {
        Passage {
            loss,
            ..Passage::tube(0.0, diameter)
        }
    }

    pub(super) fn wrong(&self) -> Option<&'static str> {
        not_above_zero(&[("the diameter", self.diameter), ("the area", self.area)]).or_else(|| {
            below_zero(&[
                ("the length", self.length),
                ("the roughness", self.roughness),
                ("the loss coefficient", self.loss),
                ("the heat transfer", self.wall.map_or(0.0, |w| w.transfer)),
            ])
        })
    }

    pub(super) fn inertia(&self) -> f64 {
        self.length / self.area
    }

    pub(crate) fn reynolds(&self, at: &Ends, flow: f64) -> f64 {
        let (_, t) = at.from(flow);
        flow.abs() * self.diameter / (self.area * at.stream(flow).viscosity(t))
    }

    fn friction(&self, reynolds: f64) -> f64 {
        let laminar = if self.slit { 96.0 } else { 64.0 };
        factor(reynolds, self.roughness / self.diameter, laminar)
    }

    fn channel<'a>(&self, flow: f64, rubs: &'a dyn Fn(f64) -> f64) -> Channel<'a> {
        Channel {
            d: self.diameter,
            flux: flow.abs() / self.area,
            rubs,
        }
    }

    /// W/(m² K) from its wall of `wall` K to `flow`.
    pub(crate) fn film(&self, at: &Ends, flow: f64, wall: f64) -> f64 {
        let (_, t) = at.from(flow);
        let (of, reynolds) = (at.stream(flow), self.reynolds(at, flow));
        if let Some(real) = of.real() {
            let rubs = |re: f64| self.friction(re);
            return self.channel(flow, &rubs).film(&real.at, wall, self.slit);
        }
        let friction = self.friction(reynolds);
        let nu = crate::body::nusselt(reynolds, of.prandtl(t), friction, self.slit);
        nu * of.conductivity(t) / self.diameter
    }

    /// Dynamic pressures lost on the way.
    fn losses(&self, reynolds: f64) -> f64 {
        let along = if self.length > 0.0 {
            self.friction(reynolds) * self.length / self.diameter
        } else {
            0.0
        };
        along + self.loss * (1.0 + SLOW_FITTINGS / reynolds.max(1e-3))
    }

    /// The total pressure `flow` loses on its way, Pa, with its sign.
    pub(crate) fn lost(&self, at: &Ends, flow: f64) -> f64 {
        let losses = self.losses(self.reynolds(at, flow));
        let (p, t) = at.from(flow);
        let of = at.stream(flow);
        let size = match of {
            // One that boils is followed along its way: `boiling`.
            crate::Substance::Liquid(_) | crate::Substance::Real(_) => {
                losses * (flow / self.area).powi(2) / (2.0 * of.density(p, t))
            }
            crate::Substance::Gas(g) => {
                gas_lost(p, g.r * t * (flow / self.area).powi(2), losses, of.gamma(t))
            }
        };
        size * flow.signum()
    }

    /// Heat that comes in through the wall, W.
    fn warmed(&self, at: &Ends, flow: f64) -> f64 {
        let Some(wall) = self.wall else { return 0.0 };
        let (_, t) = at.from(flow);
        let carried = flow.abs() * at.stream(flow).takes(t, wall.outside);
        if carried <= 0.0 {
            return 0.0;
        }
        let inside = 4.0 * self.area / self.diameter * self.length;
        carried * (wall.outside - t) * -(-wall.transfer * inside / carried).exp_m1()
    }

    /// What a fluid that may boil leaves unbalanced, Pa, and whether it reaches the speed of
    /// sound at its end. It takes up `heat` W on the way; its friction is that in the middle.
    fn boiling(&self, real: &Real, at: &Ends, flow: f64, heat: f64) -> (f64, bool) {
        let (from, to) = if flow >= 0.0 { (0, 1) } else { (1, 0) };
        let (begin, flux) = (&real.at, flow.abs() / self.area);
        let more = match flow.abs() > 1e-9 {
            true => {
                let [least, most] = real.room();
                (heat / flow.abs()).clamp(least.min(0.0), most.max(0.0))
            }
            false => 0.0,
        };
        let middle = real
            .with(0.5 * (at.p[0] + at.p[1]), begin.enthalpy + 0.5 * more)
            .at;
        let end = real.with(at.p[to], begin.enthalpy + more).at;
        let rubs = |re: f64| self.friction(re);
        let mut lost = 0.0;
        if self.length > 0.0 {
            lost += self.channel(flow, &rubs).along(&middle, self.both) * self.length;
        }
        if self.loss > 0.0 {
            // Bends and valves see both phases as one fluid.
            let reynolds = flux * self.diameter / middle.moves()[0];
            let slow = 1.0 + SLOW_FITTINGS / reynolds.max(1e-3);
            lost += self.loss * slow * flux * flux / (2.0 * middle.density);
        }
        let (back, choked) = wet::pushes_back(&end, flux);
        let speeds_up = back - at.p[to] - flux * flux * wet::carries(begin);
        let head = GRAVITY * self.rise * wet::stands(&middle);
        let sign = if from == 0 { 1.0 } else { -1.0 };
        (at.p[0] - at.p[1] - head - sign * (lost + speeds_up), choked)
    }

    /// Is `flow` as large as it can get, for a fluid that may boil?
    pub(crate) fn is_choked(&self, at: &Ends, flow: f64) -> bool {
        let real = at.stream(flow).real();
        real.is_some_and(|r| self.boiling(r, at, flow, self.warmed(at, flow)).1)
    }

    /// `made`: heat that comes into it besides that through its wall, W.
    pub(super) fn through(&self, at: &Ends, flow: f64, made: f64, plain: Through) -> Through {
        if let Some(real) = at.stream(flow).real() {
            let heat = self.warmed(at, flow);
            return Through {
                balance: self.boiling(real, at, flow, heat + made).0 / BAR,
                heat,
                ..plain
            };
        }
        let head = GRAVITY * self.rise * 0.5 * (at.density(0) + at.density(1));
        Through {
            balance: (at.p[0] - at.p[1] - head - self.lost(at, flow)) / BAR,
            heat: self.warmed(at, flow),
            ..plain
        }
    }
}

/// The total pressure a gas loses from `p` on, when its mass flow per area
/// squared times R T is `carried` and it meets `losses` dynamic pressures.
///
/// With y = p², dy = -γ C (1 + (γ+1)/2 · C / y) dK to the order of the Mach
/// number squared, where C is `carried` over γ; that is y₁ - y₂ = γ C K +
/// (γ+1)/2 · C · ln(y₁ / y₂). At the speed of sound y cannot fall further
/// however much is wanted (within 2 % of the exact flow of Fanno): from there on the loss rises straight and very
/// steeply, so that a flow a little above the choking one stands for any
/// lower pressure behind.
fn gas_lost(p: f64, carried: f64, losses: f64, gamma: f64) -> f64 {
    let start = p * p;
    let c = carried / gamma;
    // Where the Mach number at the end reaches 1: C over y there.
    let sonic = {
        let half = (gamma + 1.0) / 2.0;
        half.powf(-(gamma + 1.0) / (gamma - 1.0))
    };
    let least = c / sonic;
    let growth = (gamma + 1.0) / 2.0 * c;
    let end = |start: f64| {
        let mut y = start - carried * losses;
        for _ in 0..8 {
            y = start - carried * losses - growth * (start / y.max(least).max(1e-9 * start)).ln();
        }
        y
    };
    let y = end(start);
    if y > least && start > least {
        return p - y.sqrt();
    }
    // The choked pressure behind, and further down by what is missing.
    let floor = least.min(start);
    let missing = ((least - y.min(start)) / start).max(0.0);
    p - floor.sqrt() + 20.0 * p * missing
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gas::Gas;
    use crate::substance::{Liquid, Substance};

    fn ends(of: &Substance) -> Ends {
        Ends {
            of: [*of; 2],
            p: [3e5, 1e5],
            t: [293.15; 2],
        }
    }

    /// Laminar flow after Hagen and Poiseuille, in a tube and in a slit.
    #[test]
    fn slow_flow_of_a_liquid() {
        let water = Substance::Liquid(Liquid::WATER);
        let at = ends(&water);
        let mu = water.viscosity(293.15);
        let rho = water.density(3e5, 293.15);
        let tube = Passage::tube(2.0, 0.004);
        let flow = 0.002;
        let known = 128.0 * mu * 2.0 * flow / (rho * PI * 0.004f64.powi(4));
        assert!((tube.lost(&at, flow) / known - 1.0).abs() < 1e-3);
        let gap = Passage {
            loss: 0.0,
            ..Passage::gap(0.05, 0.05, 1e-4)
        };
        let known = 12.0 * mu * 0.05 * flow / (rho * PI * 0.05 * 1e-12);
        assert!((gap.lost(&at, flow) / known - 1.0).abs() < 1e-3);
        assert!(gap.lost(&at, -flow) < 0.0);
    }

    /// Slow gas loses what a liquid of its density does; the loss rises
    /// without a jump up to choking and beyond it.
    #[test]
    fn a_gas_thins_on_its_way() {
        let slow = gas_lost(1e5, 1e5 * 1e5 * 1e-6, 10.0, 1.4);
        assert!((slow / (0.5e5 * 1e-6 * 10.0) - 1.0).abs() < 1e-3);
        let mut before = 0.0;
        for k in 1..400 {
            let g = f64::from(k) * 0.0025;
            let lost = gas_lost(1e5, 1e10 * g * g, 5.0, 1.4);
            assert!(lost > before, "{g}");
            assert!(lost - before < 0.6e5, "{g}: {before} {lost}");
            before = lost;
        }
    }

    /// Choking of a long pipe against the exact relation of Fanno: with
    /// f L / D = 5 the flow is choked at an inlet Mach number of 0.3066.
    #[test]
    fn a_pipe_chokes_where_fanno_says() {
        let mach: f64 = 0.3066;
        let square = 1.4 * mach * mach / (1.0 + 0.2 * mach * mach).powi(6);
        let choked = |part: f64| {
            let c = 1e10 * square * part * part;
            let lost = gas_lost(1e5, c, 5.0, 1.4);
            // C/y at the end against its value at the speed of sound.
            let y = (1e5 - lost).max(1.0).powi(2);
            c / 1.4 / y / 1.2f64.powi(-6)
        };
        assert!(choked(0.93) < 1.0);
        assert!(choked(1.07) >= 1.0 - 1e-9);
    }

    #[test]
    fn a_wall_warms_the_flow_at_most_to_its_surroundings() {
        let air = Substance::Gas(Gas::AIR);
        let mut p = Passage::tube(10.0, 0.05);
        p.wall = Some(Wall {
            transfer: 20.0,
            outside: 353.15,
        });
        let at = ends(&air);
        let heat = p.warmed(&at, 0.01);
        let limit = 0.01 * air.cp(293.15) * 60.0;
        assert!(heat > 0.5 * limit && heat < limit);
        assert_eq!(p.warmed(&at, 0.0), 0.0);
    }
}
