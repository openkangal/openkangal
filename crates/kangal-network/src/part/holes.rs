// SPDX-License-Identifier: AGPL-3.0-or-later
//! Holes that turn: for cooling air through a disc or a blade, for oil
//! through a shaft. Seen from the hole the fluid comes with another
//! pressure and another temperature, and on its way outwards it is pressed
//! further (Euler's equation of turning machines in the turning frame; S. L.
//! Dixon, C. A. Hall, *Fluid Mechanics and Thermodynamics of
//! Turbomachinery*, chapter 1). Standing ones are the same without a speed.
//!
//! How much of its area a hole uses follows from its edge and its length:
//! W. F. McGreehan, M. J. Schotsch, *Flow characteristics of long orifices
//! with rotation and corner radiusing*, J. Turbomach. 110 (1988). The part of
//! it for a stream that has to turn into the hole is not in here.
//!
//! A pressure of the network is a total one, with the turning of the fluid in
//! it. Only at the edge of the room beside a disc it is that at the wall:
//! there the room says how fast the fluid turns, and the holes meet it with
//! that much more.

use super::restriction::per_area;
use super::{below_zero, not_above_zero, Acting, Ends, Through, Turn};
use crate::substance::Substance;
use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq)]
pub struct Holes {
    pub count: u32,
    pub diameter: f64,
    pub length: f64,
    /// Radius of the edge the flow enters over, m.
    pub rounding: f64,
    /// Where they begin and end, m from the axis.
    pub radii: [f64; 2],
    /// How fast the fluid before them turns, over their speed there. At the
    /// edge of the room beside a disc the room says it instead.
    pub entering: f64,
    pub turn: Turn,
}

/// Behind holes that neither end drives through something still passes, by
/// this part of what it would standing: it keeps the search going.
const LEAK: f64 = 1e-4;

/// The fluid an end of the holes takes in.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Taken {
    /// How fast it turns, rad/s.
    round: f64,
    /// J/kg of its turning that the pressure there does not have in it.
    hidden: f64,
}

/// Discharge coefficient by the Reynolds number, the edge and the length,
/// both over the diameter.
pub fn discharge(reynolds: f64, rounding: f64, length: f64) -> f64 {
    let sharp = 0.5885 + 372.0 / reynolds.max(1e4);
    let edge = 0.008 + 0.992 * (-5.5 * rounding - 3.5 * rounding * rounding).exp();
    let short = 1.0 - edge * (1.0 - sharp);
    // The jet lies down on the wall of a long hole; one still longer has
    // friction.
    let long = (1.0 + 1.3 * (-1.606 * length * length).exp()) * (0.435 + 0.021 * length);
    (1.0 - long * (1.0 - short)).clamp(0.3, 1.0)
}

impl Holes {
    pub(super) fn wrong(&self) -> Option<&'static str> {
        not_above_zero(&[
            ("the number of holes", f64::from(self.count)),
            ("the diameter", self.diameter),
        ])
        .or_else(|| {
            below_zero(&[
                ("the length", self.length),
                ("the rounding", self.rounding),
                ("the inner radius", self.radii[0]),
                ("the outer radius", self.radii[1]),
            ])
        })
        .or_else(|| (!self.entering.is_finite()).then_some("the swirl"))
    }

    fn area(&self) -> f64 {
        f64::from(self.count) * PI / 4.0 * self.diameter * self.diameter
    }

    /// What stands before end `i`; `rooms` is how fast the fluid turns, rad/s,
    /// at the ends that are the edge of a room beside a disc.
    fn taken(&self, i: usize, speed: f64, rooms: [Option<f64>; 2]) -> Taken {
        match rooms[i] {
            Some(round) => Taken {
                round,
                hidden: 0.5 * (round * self.radii[i]).powi(2),
            },
            // Flow back comes out of a room that turns with them.
            None => Taken {
                round: [self.entering, 1.0][i] * speed,
                hidden: 0.0,
            },
        }
    }

    /// The state behind the holes as it drives flow from end `i`, against
    /// the pressure at the other end.
    fn drives(&self, at: &Ends, i: usize, speed: f64, rooms: [Option<f64>; 2]) -> Ends {
        let (p, t, of) = (at.p[i], at.t[i], &at.of[i]);
        let taken = self.taken(i, speed, rooms);
        let (here, there) = (self.radii[i], self.radii[1 - i]);
        // What the turning adds to the heat of a kilogram as the holes see it
        // at their other end, J/kg.
        let lift = 0.5 * (there * speed).powi(2) - speed * taken.round * here * here;
        let (high, warm) = match of {
            Substance::Gas(_) => {
                let warm = (t + lift / of.cp(t)).max(0.1 * t);
                // The temperature that goes with the pressure there.
                let own = (t - taken.hidden / of.cp(t)).max(0.1 * t);
                let gamma = of.gamma(t);
                (p * (warm / own).powf(gamma / (gamma - 1.0)), warm)
            }
            Substance::Liquid(_) | Substance::Real(_) => {
                (p + of.density(p, t) * (lift + taken.hidden), t)
            }
        };
        let mut out = *at;
        (out.p[i], out.t[i]) = (high, warm);
        out
    }

    /// kg/s with its sign.
    fn passes(&self, at: &Ends, flow: f64, speed: f64, rooms: [Option<f64>; 2]) -> f64 {
        let (_, t) = at.from(flow);
        let thick = at.stream(flow).viscosity(t);
        let reynolds = flow.abs() * self.diameter / (self.area() * thick);
        let d = self.diameter;
        let area = self.area() * discharge(reynolds, self.rounding / d, self.length / d);
        let forward = per_area(&self.drives(at, 0, speed, rooms)).max(0.0);
        let backward = per_area(&self.drives(at, 1, speed, rooms)).min(0.0);
        area * (forward + backward + LEAK * per_area(at))
    }

    /// N·m the holes take from their shaft for `flow`.
    fn torque(&self, flow: f64, speed: f64, rooms: [Option<f64>; 2]) -> f64 {
        let i = usize::from(flow < 0.0);
        let [here, there] = [self.radii[i], self.radii[1 - i]].map(|r| r * r);
        // The fluid leaves turning with them.
        flow.abs() * (speed * there - self.taken(i, speed, rooms).round * here)
    }

    pub(super) fn through(&self, at: &Ends, flow: f64, act: &Acting, plain: Through) -> Through {
        let torque = self.torque(flow, act.speed, act.rooms);
        Through {
            balance: self.passes(at, flow, act.speed, act.rooms) - flow,
            heat: torque * act.speed,
            torque,
            ..plain
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Curve;
    use crate::gas::{Gas, Heat};
    use crate::substance::Liquid;

    fn holes(radii: [f64; 2]) -> Holes {
        Holes {
            count: 10,
            diameter: 0.002,
            length: 0.004,
            rounding: 0.0,
            radii,
            entering: 1.0,
            turn: Turn::At(Curve::constant(0.0)),
        }
    }

    /// The usual values: some 0.6 of a sharp short hole, 0.8 when it is two
    /// diameters long, nearly 1 with a round edge.
    #[test]
    fn usual_coefficients() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 0.02, "{a} {b}");
        near(discharge(1e5, 0.0, 0.0), 0.59);
        near(discharge(1e5, 0.0, 2.0), 0.80);
        near(discharge(1e5, 1.0, 0.0), 0.995);
        assert!(discharge(1e5, 0.0, 10.0) < discharge(1e5, 0.0, 2.0));
    }

    /// A liquid that turns with the holes at their start: no flow where the
    /// pressures at rest differ by ρ ω² (r₂² - r₁²) / 2. The pressure before
    /// the holes is the total one, with ρ ω² r₁² / 2 of its turning in it.
    #[test]
    fn turning_presses_outwards() {
        let water = Substance::Liquid(Liquid::WATER);
        let h = holes([0.02, 0.05]);
        let speed = 500.0;
        let turns = 0.5 * water.density(1e5, 293.15) * speed * speed;
        let rise = turns * (0.0025 - 0.0004) - turns * 0.0004;
        let flow = |more: f64| {
            let at = Ends {
                of: [water; 2],
                p: [1e5, 1e5 + rise + more],
                t: [293.15; 2],
            };
            h.passes(&at, 0.01, speed, [None; 2])
        };
        assert!(flow(-5000.0) > 0.0);
        assert!(flow(5000.0).abs() < 0.05 * flow(-5000.0));
        // It takes the moment of what it speeds up.
        let known = 0.1 * speed * (0.0025 - 0.0004);
        assert!((h.torque(0.1, speed, [None; 2]) - known).abs() < 1e-12);
    }

    /// A gas through turning axial holes that it does not turn with comes
    /// with more pressure: by hand 1 bar, 300 K, 200 m/s give 19.9 K and
    /// 1.252 bar.
    #[test]
    fn a_gas_seen_from_the_hole() {
        let air = Substance::Gas(Gas {
            heat: Heat::Constant(1004.7),
            ..Gas::AIR
        });
        let mut h = holes([0.1; 2]);
        h.entering = 0.0;
        let at = Ends {
            of: [air; 2],
            p: [1e5, 1e5],
            t: [300.0; 2],
        };
        let seen = h.drives(&at, 0, 2000.0, [None; 2]);
        assert!((seen.t[0] - 319.91).abs() < 0.01, "{}", seen.t[0]);
        assert!((seen.p[0] / 1.2522e5 - 1.0).abs() < 0.002, "{}", seen.p[0]);
    }

    /// Out of the room beside a disc whose fluid turns half as fast as the
    /// holes, 100 m/s of 200: seen from them it comes with the other 100 m/s
    /// against the pressure at the wall. By hand 1 bar with 300 K in all, so
    /// 295.02 K at the wall and 300 K for the holes: 1.0603 bar. Fluid that
    /// turns with them comes with the pressure at the wall itself.
    #[test]
    fn the_pressure_at_the_wall_of_a_room() {
        let air = Substance::Gas(Gas {
            heat: Heat::Constant(1004.7),
            ..Gas::AIR
        });
        // What is typed does not count there.
        let mut h = holes([0.1; 2]);
        h.entering = 0.0;
        let at = Ends {
            of: [air; 2],
            p: [1e5; 2],
            t: [300.0; 2],
        };
        for i in [0, 1] {
            let seen = |round: f64| h.drives(&at, i, 2000.0, [Some(round); 2]);
            let half = seen(1000.0);
            assert!((half.t[i] - 300.0).abs() < 0.01, "{}", half.t[i]);
            assert!((half.p[i] / 1.0603e5 - 1.0).abs() < 1e-3, "{}", half.p[i]);
            assert!((seen(2000.0).p[i] / 1e5 - 1.0).abs() < 1e-9);
        }
        // A liquid that turns with them at the start, but further out: the
        // rise of a turning liquid at rest in it, ρ ω² (r₂² - r₁²) / 2.
        let water = Substance::Liquid(Liquid::WATER);
        let h = holes([0.02, 0.05]);
        let at = Ends {
            of: [water; 2],
            p: [1e5; 2],
            t: [293.15; 2],
        };
        let rise = h.drives(&at, 0, 500.0, [Some(500.0), None]).p[0] - 1e5;
        let known = 0.5 * water.density(1e5, 293.15) * 250_000.0 * (0.0025 - 0.0004);
        assert!((rise / known - 1.0).abs() < 1e-9);
    }
}
