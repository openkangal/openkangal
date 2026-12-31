// SPDX-License-Identifier: AGPL-3.0-or-later
//! A gas of constant heat capacity and its flow through an area.

use super::SizingError;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gas {
    /// Heat capacity at constant pressure, J/(kg K).
    pub cp: f64,
    /// Ratio of the heat capacities.
    pub gamma: f64,
}

/// Total temperature and pressure of a flow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Total {
    pub t: f64,
    pub p: f64,
}

impl Gas {
    pub const AIR: Gas = Gas {
        cp: 1005.0,
        gamma: 1.4,
    };

    /// Lean combustion products of a jet fuel.
    pub const COMBUSTION: Gas = Gas {
        cp: 1148.0,
        gamma: 1.333,
    };

    /// The gas constant, J/(kg K).
    pub fn r(&self) -> f64 {
        self.cp * (self.gamma - 1.0) / self.gamma
    }

    /// Exponent of the temperature ratio over the pressure ratio.
    pub fn exponent(&self) -> f64 {
        (self.gamma - 1.0) / self.gamma
    }

    /// Static temperature, pressure and density of a flow of speed `c`;
    /// `None` when all its heat would not reach that speed.
    pub fn state(&self, total: Total, c: f64) -> Option<(f64, f64, f64)> {
        let t = total.t - c * c / (2.0 * self.cp);
        if t <= 0.0 {
            return None;
        }
        let p = total.p * (t / total.t).powf(1.0 / self.exponent());
        Some((t, p, p / (self.r() * t)))
    }

    pub fn sound(&self, t: f64) -> f64 {
        (self.gamma * self.r() * t).sqrt()
    }

    /// The speed at which the flow turns sonic.
    pub fn sonic(&self, total: Total) -> f64 {
        self.sound(total.t * 2.0 / (self.gamma + 1.0))
    }

    /// The subsonic velocity through `area` that carries `mass_flow` with a
    /// further velocity `swirl` across it.
    pub fn velocity(
        &self,
        total: Total,
        mass_flow: f64,
        area: f64,
        swirl: f64,
    ) -> Result<f64, SizingError> {
        let carried = |c: f64| {
            self.state(total, c.hypot(swirl))
                .map_or(0.0, |(_, _, rho)| rho * c * area)
        };
        // The flow carried grows until the velocity through the area is that
        // of sound there: the rest of the heat is in the swirl.
        let left = total.t - swirl * swirl / (2.0 * self.cp);
        let most = (2.0 * self.gamma * self.r() * left.max(0.0) / (self.gamma + 1.0)).sqrt();
        if !(carried(most) >= mass_flow) {
            return Err(SizingError::Choked);
        }
        // Newton's steps from below: the flow grows ever slower, so none goes
        // past the velocity wanted. Asked for by the thousand in a sizing.
        let mut c = 0.0f64;
        for _ in 0..100 {
            let Some((t, _, rho)) = self.state(total, c.hypot(swirl)) else {
                return Err(SizingError::Choked);
            };
            let slope = rho * area * (1.0 - (c / self.sound(t)).powi(2));
            let step = (mass_flow - rho * c * area) / slope;
            // At the velocity of sound itself nothing grows any more.
            if !step.is_finite() {
                break;
            }
            c = (c + step).clamp(0.0, most);
            if step.abs() <= 1e-15 * c {
                break;
            }
        }
        Ok(c)
    }

    /// Dynamic viscosity after Sutherland, Pa s (air; close enough for
    /// combustion products).
    pub fn viscosity(&self, t: f64) -> f64 {
        1.716e-5 * (t / 273.15).powf(1.5) * (273.15 + 110.4) / (t + 110.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flow found is the one asked for, up to the last that passes.
    #[test]
    fn a_velocity_carries_its_flow() {
        let gas = Gas::AIR;
        let total = Total {
            t: 288.15,
            p: 101_325.0,
        };
        for swirl in [0.0, 100.0, 300.0] {
            // The most by trying.
            let carried = |c: f64| gas.state(total, c.hypot(swirl)).unwrap().2 * c;
            let tries = (1..4000).map(|k| carried(0.1 * f64::from(k)));
            let most = tries.fold(0.0, f64::max);
            for part in [1e-6, 0.1, 0.5, 0.9, 0.999, 0.999_999] {
                let c = gas.velocity(total, part * most, 1.0, swirl).unwrap();
                assert!((carried(c) / (part * most) - 1.0).abs() < 1e-12, "{part}");
                assert!(c <= gas.sound(gas.state(total, c.hypot(swirl)).unwrap().0));
            }
            assert!(gas.velocity(total, 1.001 * most, 1.0, swirl).is_err());
        }
        // Swirl that needs more heat than there is.
        assert!(gas.velocity(total, 1.0, 1.0, 1000.0).is_err());
    }
}
