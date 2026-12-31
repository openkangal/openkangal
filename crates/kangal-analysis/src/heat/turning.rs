// SPDX-License-Identifier: AGPL-3.0-or-later
//! The film on surfaces that turn (docs/design/heat.md, "Turning surfaces",
//! where the readable sources are listed): a disc, a disc beside a wall, a
//! shaft, the gap between a shaft and its housing, a bore something flows
//! through. In still surroundings the turning itself moves the fluid.

use super::passing::{pipe_film, prandtl};
use kangal_flow::Fluid;

/// What turns, sizes in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TurningShape {
    /// A flat side in the open.
    Disc,
    /// A flat side `gap` from a wall that stands still, closed around.
    Facing { gap: f64 },
    /// The round outside in the open.
    Shaft,
    /// Round, with a round housing `gap` away; both sides have this film.
    Annulus { gap: f64 },
    /// A round bore with `flow` kg/s through it, so far from its mouth (0: far
    /// inside). That it turns is left out.
    Bore { flow: f64, length: f64 },
}

/// One state of a turning surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turning {
    pub shape: TurningShape,
    /// rad/s
    pub speed: f64,
    pub fluid: Fluid,
    /// Of the fluid, or of the wall across a gap, K.
    pub around: f64,
    /// The film is never less, W/(m²·K): what is there at rest.
    pub least: f64,
}

/// The film at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurningFilm {
    /// W/(m²·K)
    pub film: f64,
    /// The temperature a wall without heat would get, K: friction warms the
    /// fluid at the wall.
    pub around: f64,
    /// Was the formula measured for such a state?
    pub known: bool,
}

/// The heat from a laminar turning disc, `Nu / sqrt(Re)`, by the number of
/// Prandtl: computed from the similar solution of von Kármán's equations. At
/// 0.72 it is the published 0.3286.
const LAMINAR: [[f64; 2]; 12] = [
    [0.7, 0.32314],
    [1.0, 0.39625],
    [2.0, 0.56526],
    [5.0, 0.8533],
    [10.0, 1.13412],
    [20.0, 1.48546],
    [50.0, 2.09088],
    [100.0, 2.68715],
    [200.0, 3.43738],
    [500.0, 4.7352],
    [1000.0, 6.01622],
    // Thick fluids go with the third root.
    [1e6, 60.1622],
];

/// Straight in the logarithms; below the table with the root.
fn laminar(pr: f64) -> f64 {
    let after = LAMINAR.partition_point(|r| r[0] <= pr);
    if after == 0 {
        return LAMINAR[0][1] * (pr / LAMINAR[0][0]).sqrt();
    }
    let k = after.min(LAMINAR.len() - 1);
    let ([p, a], [q, b]) = (LAMINAR[k - 1], LAMINAR[k]);
    a * (b / a).powf((pr / p).ln() / (q / p).ln())
}

/// Between these numbers of Reynolds, with the radius of the place, the layer
/// on a disc changes from laminar to turbulent; measured from 1.8·10⁵ to
/// 3.6·10⁵.
const CHANGING: [f64; 2] = [2e5, 3e5];

/// The two laws of a disc, `a sqrt(Re)` and `b Re^0.8`, as a film over `radius`.
fn disc_film(turning: &Turning, radius: f64, a: f64, b: f64) -> f64 {
    let viscosity = turning.fluid.viscosity / turning.fluid.density;
    let speed = turning.speed.abs();
    let re = speed * radius * radius / viscosity;
    // The laminar film is the same everywhere, in the middle too.
    let calm = a * (speed / viscosity).sqrt();
    let wild = |re: f64| b * re.powf(0.8) / radius;
    let [first, last] = CHANGING;
    let film = if re <= first {
        calm
    } else if re >= last {
        wild(re)
    } else {
        let part = (re - first) / (last - first);
        (1.0 - part) * calm + part * wild(re)
    };
    film * turning.fluid.conductivity
}

impl Turning {
    /// The film at `radius` mm from the axis.
    pub fn film(&self, radius: f64) -> TurningFilm {
        let f = &self.fluid;
        let pr = prandtl(f);
        let r = 1e-3 * radius.max(1e-6);
        let viscosity = f.viscosity / f.density;
        let speed = self.speed.abs() * r;
        let reynolds = speed * r / viscosity;
        let (film, known) = match self.shape {
            // Turbulent: Dorfman, for a wall of one temperature.
            TurningShape::Disc => {
                let wild = 0.0197 * 2.6f64.powf(0.2) * pr.powf(0.6);
                (disc_film(self, r, laminar(pr), wild), true)
            }
            // Nikitenko, air, gaps of 0.018 to 0.085 of the outer radius, up to
            // a million; other fluids as on the free disc. A narrow gap conducts.
            TurningShape::Facing { gap } => {
                let calm = 0.675 * laminar(pr) / laminar(0.72);
                let wild = 0.0217 * (pr / 0.72).powf(0.6);
                let conducted = f.conductivity / (1e-3 * gap);
                let moved = disc_film(self, r, calm, wild);
                (moved.max(conducted), reynolds <= 1e6)
            }
            // Özerdem, air, 2000 to 40 000 with the diameter.
            TurningShape::Shaft => {
                let re = 2.0 * reynolds;
                let nusselt = 0.318 * re.powf(0.571) * (pr / 0.71).cbrt();
                let known = re == 0.0 || (2e3..=4e4).contains(&re);
                (nusselt * f.conductivity / (2.0 * r), known)
            }
            // Gazley's measurements as used for electric motors.
            TurningShape::Annulus { gap } => {
                let gap = 1e-3 * gap;
                let taylor = speed * gap / viscosity * (gap / r).sqrt();
                let by = pr.powf(0.27);
                let vortices = 0.212 * taylor.powf(0.63) * by;
                let wild = 0.386 * taylor.sqrt() * by;
                let moved = if taylor < 41.0 {
                    2.0
                } else if taylor < 100.0 {
                    vortices
                } else {
                    wild
                };
                (moved.max(2.0) * f.conductivity / (2.0 * gap), true)
            }
            TurningShape::Bore { flow, length } => pipe_film(f, flow, 2.0 * radius, length),
        };
        let rubbed = match self.shape {
            TurningShape::Bore { .. } => 0.0,
            _ => pr.cbrt() * speed * speed / (2.0 * f.heat_capacity),
        };
        TurningFilm {
            film: film.max(self.least),
            around: self.around + rubbed,
            known: known || film <= self.least,
        }
    }
}

#[cfg(test)]
#[path = "turning_tests.rs"]
mod tests;
