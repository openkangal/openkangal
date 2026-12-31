// SPDX-License-Identifier: AGPL-3.0-or-later
//! Natural convection: the film coefficient that a warm or cold surface
//! makes for itself in a fluid at rest, from the usual correlations between
//! the numbers of Nusselt, Rayleigh and Prandtl.
//! Each formula names its paper and where it was read; the openly readable
//! ones are listed in `docs/design/heat.md`, "Natural convection".

use crate::curve::Curve;

/// mm/s²
const GRAVITY: f64 = 9806.65;

/// A liquid or gas at rest.
#[derive(Clone, Debug, PartialEq)]
pub struct Fluid {
    /// mW/(mm·K)
    pub conductivity: Curve,
    /// Kinematic, mm²/s.
    pub viscosity: Curve,
    /// How fast heat spreads in it, mm²/s.
    pub diffusivity: Curve,
    /// 1/K; `None`: a gas, one over its temperature.
    pub expansion: Option<Curve>,
}

impl Fluid {
    /// The temperatures between which all its values are given; `None` when
    /// they are constants.
    pub(crate) fn range(&self) -> Option<[f64; 2]> {
        let all = [&self.conductivity, &self.viscosity, &self.diffusivity];
        let ranges = all.into_iter().chain(&self.expansion);
        let ranges = ranges.filter_map(Curve::range);
        ranges.reduce(|a, b| [a[0].max(b[0]), a[1].min(b[1])])
    }

    pub(crate) fn is_usable(&self) -> bool {
        let all = [&self.conductivity, &self.viscosity, &self.diffusivity];
        all.into_iter()
            .chain(&self.expansion)
            .all(|c| c.least() > 0.0)
    }
}

/// The shape and place of a surface in the fluid; sizes in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Surface {
    /// An upright wall, or a round one that is wide against its height.
    Upright {
        height: f64,
    },
    /// A level face that looks up; `size` is its area over its outline.
    LooksUp {
        size: f64,
    },
    LooksDown {
        size: f64,
    },
    LyingCylinder {
        diameter: f64,
    },
    Ball {
        diameter: f64,
    },
}

impl Surface {
    pub(crate) fn size(&self) -> f64 {
        match *self {
            Surface::Upright { height: l }
            | Surface::LooksUp { size: l }
            | Surface::LooksDown { size: l }
            | Surface::LyingCylinder { diameter: l }
            | Surface::Ball { diameter: l } => l,
        }
    }

    /// The film coefficient, mW/(mm²·K), of the surface at `t` in a fluid
    /// at `around`.
    pub fn film(&self, fluid: &Fluid, t: f64, around: f64) -> f64 {
        let [rayleigh, prandtl] = self.numbers(fluid, t, around);
        let nusselt = self.nusselt(rayleigh, prandtl, t >= around);
        nusselt * fluid.conductivity.at(0.5 * (t + around)) / self.size()
    }

    /// The numbers of Rayleigh and Prandtl. The fluid is taken at the mean
    /// of the two temperatures.
    pub(crate) fn numbers(&self, fluid: &Fluid, t: f64, around: f64) -> [f64; 2] {
        let mean = 0.5 * (t + around);
        let expansion = match &fluid.expansion {
            Some(c) => c.at(mean),
            None => 1.0 / mean.max(1.0),
        };
        let (nu, a) = (fluid.viscosity.at(mean), fluid.diffusivity.at(mean));
        let drive = GRAVITY * expansion * (t - around).abs();
        [drive * self.size().powi(3) / (nu * a), nu / a]
    }

    fn nusselt(&self, ra: f64, prandtl: f64, warm: bool) -> f64 {
        // How much the Prandtl number holds the stream back.
        let hold = |c: f64| 1.0 + (c / prandtl).powf(9.0 / 16.0);
        match self {
            // Churchill and Chu, Int. J. Heat Mass Transfer 18 (1975) 1323.
            Surface::Upright { .. } => {
                let drive = 0.387 * ra.powf(1.0 / 6.0) / hold(0.492).powf(8.0 / 27.0);
                (0.825 + drive).powi(2)
            }
            // Churchill and Chu, Int. J. Heat Mass Transfer 18 (1975) 1049.
            Surface::LyingCylinder { .. } => {
                let drive = 0.387 * ra.powf(1.0 / 6.0) / hold(0.559).powf(8.0 / 27.0);
                (0.60 + drive).powi(2)
            }
            // Churchill, in the Heat Exchanger Design Handbook (1983).
            Surface::Ball { .. } => 2.0 + 0.589 * ra.powf(0.25) / hold(0.469).powf(4.0 / 9.0),
            // McAdams, Heat Transmission (1954). Below a warm face and above
            // a cold one the fluid lies in layers and hardly moves.
            _ if self.rises(warm) => rising(ra),
            _ => 0.27 * ra.powf(0.25),
        }
    }

    /// A level face from which the fluid moves away by itself.
    fn rises(&self, warm: bool) -> bool {
        match self {
            Surface::LooksUp { .. } => warm,
            Surface::LooksDown { .. } => !warm,
            _ => false,
        }
    }

    /// The Rayleigh numbers for which the formula is given, and the least
    /// Prandtl number, on a warm or a cold surface.
    pub(crate) fn known(&self, warm: bool) -> Known {
        let (rayleigh, prandtl) = match self {
            Surface::Upright { .. } => ([0.1, 1e12], 0.0),
            Surface::LyingCylinder { .. } => ([1e-5, 1e12], 0.0),
            // Given for 0.7 and more, by which air is meant too: 0.703 to
            // 0.786 in our table.
            Surface::Ball { .. } => ([0.0, 1e11], 0.7),
            _ if self.rises(warm) => ([1e4, 1e11], 0.0),
            _ => ([1e5, 1e11], 0.0),
        };
        Known { rayleigh, prandtl }
    }
}

/// Where a formula holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Known {
    pub rayleigh: [f64; 2],
    pub prandtl: f64,
}

/// Above a warm level face. The sources change from the first law to the
/// second at 10⁷, with a jump of 6 %, on which the temperatures would not
/// settle; here the change is made at 4.7·10⁶, where the two meet.
fn rising(ra: f64) -> f64 {
    (0.54 * ra.powf(0.25)).max(0.15 * ra.cbrt())
}

#[cfg(test)]
#[path = "natural_tests.rs"]
mod tests;
