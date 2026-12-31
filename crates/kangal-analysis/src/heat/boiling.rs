// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wall on which a liquid boils (docs/design/heat.md, "Boiling walls"): the heat the bubbles
//! take, and the most they can take before a film of vapour lies on the wall. SI units; the
//! curve that comes out is in the units of `kangal-heat`.

use super::Curve;
use crate::structure::BodyFace;
use crate::supports::set;
use crate::Meshed;

/// m/s²
const GRAVITY: f64 = 9.806_65;
/// Zuber 1958, for a wide level plate.
const MOST: f64 = 0.131;
/// W/(m²·K) to mW/(mm²·K).
const PER_AREA: f64 = 1e-3;
/// The curve goes on so many times as far as the limit, that a wall past it is found and told.
const BEYOND: f64 = 5.0;
const POINTS: usize = 160;

/// A liquid at rest or passing that boils on a wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boiling {
    /// The film while nothing boils, W/(m²·K); it goes on beside the bubbles.
    pub film: f64,
    /// The liquid far from the wall, K; not above `boils`.
    pub around: f64,
    pub boils: f64,
    pub liquid: BoilingLiquid,
    /// How well liquid and surface go together, and how that follows the Prandtl number
    /// (Rohsenow 1952): 0.0128 and 1 for water on polished copper.
    pub surface: f64,
    pub exponent: f64,
}

/// Values where it boils.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoilingLiquid {
    /// kg/m³
    pub liquid: f64,
    pub vapour: f64,
    /// J/kg
    pub latent: f64,
    /// N/m
    pub tension: f64,
    /// Pa s, W/(m·K), J/(kg·K)
    pub viscosity: f64,
    pub conductivity: f64,
    pub heat_capacity: f64,
}

impl Boiling {
    pub fn is_usable(&self) -> bool {
        let l = &self.liquid;
        let all = [
            self.surface,
            self.boils,
            self.around,
            l.liquid,
            l.vapour,
            l.latent,
            l.tension,
            l.viscosity,
            l.conductivity,
            l.heat_capacity,
        ];
        all.iter().all(|v| *v > 0.0 && v.is_finite())
            && self.film >= 0.0
            && self.around <= self.boils
            && l.vapour < l.liquid
    }

    /// What the bubbles take from a wall at `t` K, W/m² (Rohsenow 1952).
    pub fn bubbles(&self, t: f64) -> f64 {
        let l = &self.liquid;
        let over = (t - self.boils).max(0.0);
        let prandtl = l.viscosity * l.heat_capacity / l.conductivity;
        let bubble = (GRAVITY * (l.liquid - l.vapour) / l.tension).sqrt();
        let warm = l.heat_capacity * over / (self.surface * l.latent * prandtl.powf(self.exponent));
        l.viscosity * l.latent * bubble * warm.powi(3)
    }

    /// All the heat from a wall at `t` K, W/m²: the film and the bubbles side by side
    /// (Rohsenow 1953).
    pub fn heat(&self, t: f64) -> f64 {
        self.film * (t - self.around) + self.bubbles(t)
    }

    /// The most heat the bubbles can carry off, W/m² (Zuber 1958); more in a liquid colder
    /// than it boils (Ivey and Morris 1962).
    pub fn critical(&self) -> f64 {
        let l = &self.liquid;
        let rise = (l.tension * GRAVITY * (l.liquid - l.vapour) / l.vapour.powi(2)).powf(0.25);
        let cold = l.heat_capacity * (self.boils - self.around) / l.latent;
        MOST * l.latent * l.vapour * rise * (1.0 + 0.1 * (l.liquid / l.vapour).powf(0.75) * cold)
    }

    /// The temperature of the wall at which the bubbles take the most they can, K.
    pub fn limit(&self) -> f64 {
        // Their heat grows with the third power.
        let one = self.bubbles(self.boils + 1.0);
        self.boils + (self.critical() / one).cbrt()
    }

    /// The film coefficient over the temperature of the wall, mW/(mm²·K).
    pub fn curve(&self) -> Option<Curve> {
        let most = BEYOND * (self.limit() - self.boils);
        let at = |t: f64| {
            let apart = t - self.around;
            let more = match self.bubbles(t) {
                q if q > 0.0 => q / apart,
                _ => 0.0,
            };
            [t, (self.film + more) * PER_AREA]
        };
        let points = (0..=POINTS).map(|k| {
            // Closer together where it begins.
            let part = k as f64 / POINTS as f64;
            at(self.boils + most * part * part)
        });
        Curve::new(points.collect())
    }
}

/// The highest of `temperature` on `faces` of one body, whose nodes begin at `from`; `None`
/// when one is not on the mesh.
pub fn warmest_on(
    meshed: &Meshed,
    faces: &[BodyFace],
    from: usize,
    temperature: &[f64],
) -> Option<f64> {
    let mesh = &meshed.mesh;
    let mut out = f64::NEG_INFINITY;
    for f in faces {
        for &(element, side) in mesh.side_sets.get(&set(f.face))? {
            let (ty, conn) = mesh.find_element(element as usize)?;
            for i in *ty.faces().get(side as usize)? {
                out = out.max(*temperature.get(from + conn[*i] as usize)?);
            }
        }
    }
    out.is_finite().then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Water at one atmosphere on polished copper.
    fn water() -> Boiling {
        Boiling {
            film: 0.0,
            around: 373.15,
            boils: 373.15,
            liquid: BoilingLiquid {
                liquid: 957.9,
                vapour: 0.5956,
                latent: 2.257e6,
                tension: 0.0589,
                viscosity: 2.79e-4,
                conductivity: 0.6687,
                heat_capacity: 4217.0,
            },
            surface: 0.0128,
            exponent: 1.0,
        }
    }

    /// By hand from the formulas: a plate at 118 °C gives 836 kW/m² to boiling water, and
    /// 1.1 MW/m² is the most.
    #[test]
    fn a_copper_plate_boils_water() {
        let b = water();
        assert!(
            (b.bubbles(391.15) / 836e3 - 1.0).abs() < 0.02,
            "{}",
            b.bubbles(391.15)
        );
        assert!(
            (b.critical() / 1.107e6 - 1.0).abs() < 0.01,
            "{}",
            b.critical()
        );
        let limit = b.limit();
        assert!((b.bubbles(limit) / b.critical() - 1.0).abs() < 1e-9);
        assert!((limit - 373.15 - 19.77).abs() < 0.3, "{limit}");
        // Three times as warm above boiling: 27 times the heat.
        let grows = b.bubbles(b.boils + 30.0) / b.bubbles(b.boils + 10.0);
        assert!((grows - 27.0).abs() < 1e-9);
    }

    #[test]
    fn the_curve_goes_on_from_the_plain_film() {
        let b = Boiling {
            film: 900.0,
            around: 350.0,
            ..water()
        };
        assert!(b.is_usable() && b.curve().is_some());
        assert_eq!(b.heat(360.0), 9000.0);
        assert!(b.critical() > water().critical());
        assert!(!Boiling { around: 380.0, ..b }.is_usable());
    }
}
