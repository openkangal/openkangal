// SPDX-License-Identifier: AGPL-3.0-or-later
//! The formulas a heat computation is checked with by hand. Pure functions
//! in the units of the crate; each [`Formula`] names its source.
//! Design: `docs/design/heat.md`, "Hand calculation".

use std::f64::consts::PI;

/// Which formula, for its name and source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formula {
    Wall,
    Cylinder,
    Sphere,
    Fin,
    LumpedBody,
    HalfSpace,
}

impl Formula {
    pub fn title(self) -> &'static str {
        match self {
            Formula::Wall => "Plane wall",
            Formula::Cylinder => "Hollow cylinder",
            Formula::Sphere => "Hollow sphere",
            Formula::Fin => "Straight fin",
            Formula::LumpedBody => "Body of even temperature",
            Formula::HalfSpace => "Thick body, sudden surface temperature",
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            Formula::Wall | Formula::Cylinder | Formula::Sphere => {
                "Fourier's law, thermal resistances in series"
            }
            Formula::Fin => "one-dimensional fin equation with a cooled tip",
            Formula::LumpedBody => "heat balance of a body, valid for Biot numbers below 0.1",
            Formula::HalfSpace => "similarity solution of the heat equation (error function)",
        }
    }
}

/// What is on one side of a wall. Temperatures of one formula are all in K
/// or all in °C.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    /// The surface has this temperature.
    Held(f64),
    /// `film` in mW/(mm²·K).
    Fluid { film: f64, around: f64 },
}

/// A body that heat crosses one way; sizes in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shell {
    Wall { thickness: f64, area: f64 },
    Cylinder { inner: f64, outer: f64, length: f64 },
    Sphere { inner: f64, outer: f64 },
}

impl Shell {
    pub fn formula(self) -> Formula {
        match self {
            Shell::Wall { .. } => Formula::Wall,
            Shell::Cylinder { .. } => Formula::Cylinder,
            Shell::Sphere { .. } => Formula::Sphere,
        }
    }

    /// K/mW between the two surfaces.
    pub fn resistance(self, conductivity: f64) -> f64 {
        match self {
            Shell::Wall { thickness, area } => thickness / (conductivity * area),
            Shell::Cylinder {
                inner,
                outer,
                length,
            } => (outer / inner).ln() / (2.0 * PI * conductivity * length),
            Shell::Sphere { inner, outer } => {
                (1.0 / inner - 1.0 / outer) / (4.0 * PI * conductivity)
            }
        }
    }

    /// The first (inner) and the second (outer) surface, mm².
    pub fn areas(self) -> [f64; 2] {
        match self {
            Shell::Wall { area, .. } => [area, area],
            Shell::Cylinder {
                inner,
                outer,
                length,
            } => [inner, outer].map(|r| 2.0 * PI * r * length),
            Shell::Sphere { inner, outer } => [inner, outer].map(|r| 4.0 * PI * r * r),
        }
    }
}

/// The steady state of a [`Shell`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Through {
    /// From the first side to the second, mW.
    pub heat: f64,
    /// Of the first and the second surface.
    pub surfaces: [f64; 2],
}

/// Steady heat through a shell between two sides, the first the inner one.
pub fn through(shell: Shell, conductivity: f64, sides: [Side; 2]) -> Through {
    let areas = shell.areas();
    let ends = [0, 1].map(|i| match sides[i] {
        Side::Held(t) => (t, 0.0),
        Side::Fluid { film, around } => (around, 1.0 / (film * areas[i])),
    });
    let all = ends[0].1 + shell.resistance(conductivity) + ends[1].1;
    let heat = (ends[0].0 - ends[1].0) / all;
    Through {
        heat,
        surfaces: [ends[0].0 - heat * ends[0].1, ends[1].0 + heat * ends[1].1],
    }
}

/// A fin of the same section all along, cooled around and at its tip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fin {
    pub length: f64,
    /// The section, mm², and its outline, mm.
    pub section: f64,
    pub outline: f64,
    pub conductivity: f64,
    /// mW/(mm²·K).
    pub film: f64,
    pub root: f64,
    pub around: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FinResult {
    /// Out of the wall into the fin, mW.
    pub heat: f64,
    pub tip: f64,
    /// Against a fin that is everywhere as warm as its root.
    pub efficiency: f64,
}

pub fn fin(f: &Fin) -> FinResult {
    let m = (f.film * f.outline / (f.conductivity * f.section)).sqrt();
    let end = f.film / (m * f.conductivity);
    let (s, c) = ((m * f.length).sinh(), (m * f.length).cosh());
    let over = f.root - f.around;
    let part = (s + end * c) / (c + end * s);
    let surface = f.outline * f.length + f.section;
    FinResult {
        heat: m * f.conductivity * f.section * over * part,
        tip: f.around + over / (c + end * s),
        efficiency: m * f.conductivity * f.section * part / (f.film * surface),
    }
}

/// A body so small or so conductive that its temperature is even.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LumpedBody {
    pub volume: f64,
    pub surface: f64,
    /// mJ/(mm³·K).
    pub capacity: f64,
    pub conductivity: f64,
    pub film: f64,
    pub start: f64,
    pub around: f64,
}

impl LumpedBody {
    /// s; after it 63 % of the change is over.
    pub fn time_constant(&self) -> f64 {
        self.capacity * self.volume / (self.film * self.surface)
    }

    /// Above 0.1 the temperature inside is not even.
    pub fn biot(&self) -> f64 {
        self.film * self.volume / (self.surface * self.conductivity)
    }

    pub fn at(&self, time: f64) -> f64 {
        self.around + (self.start - self.around) * (-time / self.time_constant()).exp()
    }
}

/// A thick body whose surface suddenly gets another temperature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HalfSpace {
    pub conductivity: f64,
    /// mJ/(mm³·K).
    pub capacity: f64,
    pub start: f64,
    pub surface: f64,
}

impl HalfSpace {
    fn spread(&self, time: f64) -> f64 {
        2.0 * (self.conductivity / self.capacity * time).sqrt()
    }

    /// At `depth` mm under the surface after `time` s, above 0.
    pub fn at(&self, depth: f64, time: f64) -> f64 {
        self.start + (self.surface - self.start) * erfc(depth / self.spread(time))
    }

    /// The heat taken up through 1 mm² of the surface, mJ/mm².
    pub fn taken_up(&self, time: f64) -> f64 {
        self.capacity * (self.surface - self.start) * self.spread(time) / PI.sqrt()
    }
}

/// The complementary error function for `x` from 0 on.
pub fn erfc(x: f64) -> f64 {
    let scale = (-x * x).exp() / PI.sqrt();
    if x < 2.5 {
        // erf = 2 x exp(-x²)/√π Σ (2x²)^n / (1·3·5···(2n+1))
        let (mut term, mut sum) = (1.0, 1.0);
        for n in 1..100 {
            term *= 2.0 * x * x / f64::from(2 * n + 1);
            sum += term;
        }
        return 1.0 - 2.0 * x * scale * sum;
    }
    // The continued fraction x + (1/2)/(x + 1/(x + (3/2)/(x + ...))).
    let below = (1..=60)
        .rev()
        .fold(x, |rest, n| x + 0.5 * f64::from(n) / rest);
    scale / below
}

#[cfg(test)]
#[path = "hand_tests.rs"]
mod tests;
