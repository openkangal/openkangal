// SPDX-License-Identifier: AGPL-3.0-or-later
//! Damp grains: every contact keeps a bridge of water that pulls until it is
//! drawn too long (docs/design/bulk-grains-in-depth.md). C. D. Willett et
//! al., Langmuir 16 (2000), in the short form.

use crate::error::ParticleError;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Damp {
    /// kg of water by kg of dry grains.
    pub share: f64,
    /// kg/m³.
    pub density: f64,
    /// N/m.
    pub tension: f64,
    /// rad, up to 50°.
    pub wetting: f64,
    /// Pa·s; 0 leaves out what the water slows down.
    pub viscosity: f64,
}

/// A new contact takes this part of the water a grain had at the start.
pub(super) const TAKES: f64 = 1.0 / 6.0;
/// Closer than this part of the radius roughness keeps the water apart.
const ROUGH: f64 = 1e-3;
/// Above this part of the radius cubed a bridge is none any more, but mud.
const MUD: f64 = 0.1;

/// Of a bridge now: N, above 0 pulls, and N·s/m against the motion.
pub(super) struct Bridge {
    pub pull: f64,
    pub slows: f64,
}

impl Damp {
    pub(super) fn check(&self) -> Result<(), ParticleError> {
        let good = self.share > 0.0
            && self.share < 1.0
            && self.density > 0.0
            && self.tension > 0.0
            && self.viscosity >= 0.0
            && self.viscosity.is_finite();
        if !good {
            return ParticleError::input("the values of the water cannot be used");
        }
        if !(0.0..=50f64.to_radians()).contains(&self.wetting) {
            return ParticleError::input(
                "water that wets by an angle of more than 50 degrees makes no such bridges",
            );
        }
        Ok(())
    }

    /// Is a grain of this mass, whose balls have at least this radius, still
    /// damp and not in mud?
    pub(super) fn fits(&self, mass: f64, least: f64) -> Result<(), ParticleError> {
        // Two grains give to one bridge.
        let volume = 2.0 * TAKES * self.water(mass) / least.powi(3);
        if volume > MUD {
            return ParticleError::input(format!(
                "so much water makes mud: its bridges would be {volume:.2} of the radius cubed, \
                 and up to {MUD} holds"
            ));
        }
        Ok(())
    }

    /// m³ a grain of `mass` has.
    pub(super) fn water(&self, mass: f64) -> f64 {
        self.share * mass / self.density
    }

    /// The gap at which a bridge of this volume breaks, m. `twice` is 2r with
    /// 1/r = 1/r₁ + 1/r₂.
    pub fn breaks(&self, volume: f64, twice: f64) -> f64 {
        let v = volume / twice.powi(3);
        twice * (1.0 + 0.5 * self.wetting) * (v.cbrt() + 0.1 * v.powf(2.0 / 3.0))
    }

    /// N at this gap, m; 0 and below: they touch.
    pub fn pull(&self, volume: f64, twice: f64, gap: f64) -> f64 {
        let x = gap.max(0.0) / (2.0 * (volume / twice).sqrt());
        2.0 * PI * twice * self.tension * self.wetting.cos() / (1.0 + 2.1 * x + 10.0 * x * x)
    }

    pub(super) fn bridge(&self, volume: f64, twice: f64, gap: f64) -> Bridge {
        let radius = 0.5 * twice;
        Bridge {
            pull: self.pull(volume, twice, gap),
            slows: 6.0 * PI * self.viscosity * radius * radius / gap.max(ROUGH * radius),
        }
    }

    /// The strongest that slowing gets, N·s/m: it limits the step.
    pub(super) fn slows_most(&self, radius: f64) -> f64 {
        6.0 * PI * self.viscosity * radius / ROUGH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bridge_pulls_and_breaks_as_told() {
        let damp = |degrees: f64| Damp {
            share: 0.01,
            density: 1000.0,
            tension: 0.072,
            wetting: degrees.to_radians(),
            viscosity: 1e-3,
        };
        let volume = 0.01 * 1e-9;
        for (degrees, breaks, pulls) in [
            (0.0, 0.220_085, [452.389, 345.335, 99.426, 34.534]),
            (30.0, 0.277_703, [391.781, 299.069, 86.106, 29.907]),
        ] {
            let d = damp(degrees);
            let gap = d.breaks(volume, 1e-3) * 1e3;
            assert!((gap - breaks).abs() < 1e-6, "{gap}");
            for (s, want) in [0.0, 0.02, 0.1, 0.2].into_iter().zip(pulls) {
                let own = d.pull(volume, 1e-3, s * 1e-3) * 1e6;
                assert!((own - want).abs() < 1e-3, "{own} for {want}");
            }
        }
        // 1 % of water in balls of 2 mm.
        let mass = 2650.0 * 4.0 / 3.0 * PI * 1e-9;
        let bridge = 2.0 * TAKES * damp(0.0).water(mass) / 1e-9;
        assert!((bridge - 0.037).abs() < 1e-4);
        assert!(damp(0.0).fits(mass, 1e-3).is_ok());
        let wet = Damp {
            share: 0.05,
            ..damp(0.0)
        };
        assert!(wet.fits(mass, 1e-3).is_err());
        assert!(damp(60.0).check().is_err());
    }
}
