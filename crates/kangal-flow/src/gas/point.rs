// SPDX-License-Identifier: AGPL-3.0-or-later
//! The state of the gas at a point, and the five things that are kept: mass,
//! momentum along three directions, and energy.

use super::Gas;
use glam::DVec3;
use std::ops::{Add, AddAssign, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Point {
    /// Seen from outside, m/s.
    pub velocity: DVec3,
    /// Pa
    pub pressure: f64,
    /// K
    pub temperature: f64,
}

/// Mass, momentum and energy: in a cubic metre, or passing per second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Five {
    pub mass: f64,
    pub momentum: DVec3,
    pub energy: f64,
}

impl Point {
    pub fn density(&self, gas: &Gas) -> f64 {
        gas.density_at(self.pressure, self.temperature)
    }

    /// The speed of sound, m/s.
    pub fn sound(&self, gas: &Gas) -> f64 {
        gas.sound_at(self.pressure, self.temperature)
    }

    /// Of a kilogram, with its motion, J/kg.
    pub fn total_enthalpy(&self, gas: &Gas) -> f64 {
        gas.enthalpy_at(self.pressure, self.temperature) + 0.5 * self.velocity.length_squared()
    }

    /// What a cubic metre holds.
    pub fn held(&self, gas: &Gas) -> Five {
        let density = self.density(gas);
        Five {
            mass: density,
            momentum: self.velocity * density,
            energy: density * self.total_enthalpy(gas) - self.pressure,
        }
    }

    /// The point that holds this. Neither density nor pressure is looked at.
    pub fn of(held: Five, gas: &Gas) -> Point {
        let velocity = held.momentum / held.mass;
        let inner = held.energy - 0.5 * held.momentum.dot(velocity);
        let (pressure, temperature) = gas.holding(inner / held.mass, held.mass);
        Point {
            velocity,
            pressure,
            temperature,
        }
    }

    /// What passes with the gas through an area that sweeps `swept` m³/s itself.
    pub fn passes(&self, gas: &Gas, area: DVec3, swept: f64) -> Five {
        let mass = self.density(gas) * (self.velocity.dot(area) - swept);
        self.carried(gas, mass) + Five::push(self.pressure, area, swept)
    }

    /// What `mass` kg/s of this gas bring.
    pub fn carried(&self, gas: &Gas, mass: f64) -> Five {
        Five {
            mass,
            momentum: self.velocity * mass,
            energy: self.total_enthalpy(gas) * mass,
        }
    }
}

impl Five {
    /// The push of a pressure on an area, and its work where the area moves.
    pub fn push(pressure: f64, area: DVec3, swept: f64) -> Five {
        Five {
            mass: 0.0,
            momentum: area * pressure,
            energy: pressure * swept,
        }
    }

    pub fn turned(self, by: impl Fn(DVec3) -> DVec3) -> Five {
        Five {
            momentum: by(self.momentum),
            ..self
        }
    }
}

impl Add for Five {
    type Output = Five;
    fn add(self, o: Five) -> Five {
        Five {
            mass: self.mass + o.mass,
            momentum: self.momentum + o.momentum,
            energy: self.energy + o.energy,
        }
    }
}

impl Mul<f64> for Five {
    type Output = Five;
    fn mul(self, f: f64) -> Five {
        Five {
            mass: self.mass * f,
            momentum: self.momentum * f,
            energy: self.energy * f,
        }
    }
}

impl Neg for Five {
    type Output = Five;
    fn neg(self) -> Five {
        self * -1.0
    }
}

impl Sub for Five {
    type Output = Five;
    fn sub(self, o: Five) -> Five {
        self + -o
    }
}

impl AddAssign for Five {
    fn add_assign(&mut self, o: Five) {
        *self = *self + o;
    }
}
