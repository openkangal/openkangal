// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shafts with their inertia, what turns and brakes them besides the
//! machines of the network, and the faces the pressures push on.

use crate::curve::Curve;
use crate::substance::Substance;

#[derive(Clone, Debug, PartialEq)]
pub struct Shaft {
    pub name: String,
    /// Of all that turns with it, kg m².
    pub inertia: f64,
    /// Speed at the start, rad/s.
    pub start: f64,
    /// Its speed over time when something holds it, rad/s; its torque is
    /// then what is found.
    pub held: Option<Curve>,
    /// Friction of its bearings, N·m, and that which grows with the speed,
    /// N·m s.
    pub friction: [f64; 2],
    /// The part of the power of what drives it that arrives.
    pub passed: f64,
}

/// A motor, a starter, a generator or a load.
#[derive(Clone, Debug, PartialEq)]
pub struct Motor {
    pub name: String,
    pub shaft: usize,
    pub torque: Torque,
    /// Times this over time; -1 turns a motor into a brake.
    pub course: Curve,
    pub control: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Torque {
    /// N·m over the speed, rad/s.
    BySpeed(Curve),
    /// W at any speed; below a hundredth of the speed given, rad/s, the
    /// torque does not grow any more.
    Power { power: f64, rated: f64 },
    /// Grows with the square of the speed, as that of a propeller: N·m at
    /// rad/s.
    Square { torque: f64, speed: f64 },
}

impl Motor {
    /// N·m on the shaft; positive turns it faster.
    pub(crate) fn drives(&self, time: f64, speed: f64, signal: f64) -> f64 {
        let own = match &self.torque {
            Torque::BySpeed(c) => c.at(speed),
            Torque::Power { power, rated } => power / speed.max(0.01 * rated),
            Torque::Square { torque, speed: at } => torque * speed * speed.abs() / (at * at),
        };
        let part = self.course.at(time) * signal;
        // A brake holds a standing shaft; it does not turn it backwards. One
        // that follows the square has the sign of the speed by itself.
        let square = matches!(self.torque, Torque::Square { .. });
        let still = match part < 0.0 && !square {
            true => (speed / 0.5).clamp(-1.0, 1.0),
            false => 1.0,
        };
        own * part * still
    }
}

impl Shaft {
    /// What friction takes, N·m. Near rest it fades, or it would turn a
    /// standing shaft.
    pub(crate) fn rubs(&self, speed: f64) -> f64 {
        self.friction[0] * (speed / 0.1).tanh() + self.friction[1] * speed
    }
}

/// What the flow through a wheel pushes it with along the axis: its
/// momentum and the pressure in it where it enters or leaves. A radial flow
/// pushes nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub name: String,
    pub shaft: usize,
    /// The link that flows, the node that has its state there.
    pub link: usize,
    pub node: usize,
    /// Across the flow, m².
    pub area: f64,
    /// Cosine of the angle between the flow and the axis.
    pub along: f64,
    /// Into the wheel, or out of it.
    pub enters: bool,
}

impl Stream {
    /// N along the axis for `flow`, kg/s, of the total state `p`, `t`,
    /// against `ambient` elsewhere on the shaft.
    pub(crate) fn push(&self, of: &Substance, p: f64, t: f64, flow: f64, ambient: f64) -> f64 {
        let dense = of.density(p, t);
        let speed = |rho: f64| flow / (rho * self.area);
        let still = match of {
            Substance::Liquid(_) | Substance::Real(_) => p - 0.5 * dense * speed(dense).powi(2),
            Substance::Gas(g) => {
                // From the total to the static state; at the speed of sound
                // it ends.
                let gamma = g.gamma(t);
                let least = 2.0 / (gamma + 1.0);
                let mut cold: f64 = 1.0;
                for _ in 0..30 {
                    let rho = dense * cold.powf(1.0 / (gamma - 1.0));
                    cold = (1.0 - speed(rho).powi(2) / (2.0 * g.cp(t) * t)).max(least);
                }
                p * cold.powf(gamma / (gamma - 1.0))
            }
        };
        // The density that belongs to this pressure without heat.
        let rho = match of {
            Substance::Liquid(_) | Substance::Real(_) => dense,
            Substance::Gas(g) => dense * (still / p).powf(1.0 / g.gamma(t)),
        };
        let inwards = if self.enters { 1.0 } else { -1.0 };
        let pushes = (still - ambient) * self.area * self.along.signum();
        inwards * (pushes + self.along * flow.abs() * speed(rho).abs())
    }
}

/// A face of a part on a shaft that the fluid pushes along the axis.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub name: String,
    pub shaft: usize,
    /// The nodes whose pressure stands at its inner and its outer edge;
    /// between them the pressure grows with the area.
    pub nodes: [usize; 2],
    /// Radii of the edges, m.
    pub inner: f64,
    pub outer: f64,
    /// 1 pushes along the axis, -1 against it.
    pub side: f64,
}

impl Face {
    /// N, against `ambient` elsewhere on the shaft.
    pub(crate) fn push(&self, p: [f64; 2], ambient: f64) -> f64 {
        let area = std::f64::consts::PI * (self.outer * self.outer - self.inner * self.inner);
        self.side * (0.5 * (p[0] + p[1]) - ambient) * area
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gas::{Gas, Heat};
    use crate::substance::Liquid;

    fn eye(enters: bool) -> Stream {
        Stream {
            name: String::new(),
            shaft: 0,
            link: 0,
            node: 0,
            area: 1e-3,
            along: 1.0,
            enters,
        }
    }

    /// Of a liquid the push is that of the total pressure and of half the
    /// momentum: (p₀ - pₐ) A + ṁ² / (2 ρ A).
    #[test]
    fn a_liquid_enters_a_wheel() {
        let water = Substance::Liquid(Liquid::WATER);
        let rho = water.density(3e5, 293.15);
        let known = 2e5 * 1e-3 + 25.0 / (2.0 * rho * 1e-3);
        let found = eye(true).push(&water, 3e5, 293.15, 5.0, 1e5);
        assert!((found / known - 1.0).abs() < 1e-12);
        let leaves = eye(false).push(&water, 3e5, 293.15, 5.0, 1e5);
        assert_eq!(leaves, -found);
    }

    /// Of a gas at Mach 0.5 the impulse is p A (1 + γ M²).
    #[test]
    fn a_gas_enters_a_wheel() {
        let gas = Gas {
            r: 287.0,
            heat: Heat::Constant(1004.5),
            ..Gas::AIR
        };
        let (mach, t): (f64, f64) = (0.5, 288.15);
        let hot = 1.0 + 0.2 * mach * mach;
        let still = 1e5 / hot.powf(3.5);
        let speed = mach * (1.4 * 287.0 * t / hot).sqrt();
        let flow = still / (287.0 * t / hot) * speed * 1e-3;
        let found = eye(true).push(&Substance::Gas(gas), 1e5, t, flow, 0.0);
        let known = still * 1e-3 * (1.0 + 1.4 * mach * mach);
        assert!((found / known - 1.0).abs() < 1e-6, "{found} {known}");
    }
}
