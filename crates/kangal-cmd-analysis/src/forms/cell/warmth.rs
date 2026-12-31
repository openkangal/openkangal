// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the solid and the filler of a cell are, and how the cell grows with
//! the warmth.

use crate::analysis::Settings;
use crate::material::Material;
use kangal_generate::{CellStiffness, Stuffs};
use kangal_matdata::ROOM_TEMPERATURE;
use kangal_mixture::{growth_of_two, Constants, Stuff};
use kangal_topology::elastic::stiffness::isotropic;

/// One stuff that is the same in every direction.
#[derive(Clone, Copy, Debug)]
pub(super) struct One {
    pub young: f64,
    pub poisson: f64,
    /// kg/m³.
    pub density: f64,
    /// 1/K; none: not known.
    pub growth: Option<f64>,
    /// W/(m K); none: not known.
    pub conductivity: Option<f64>,
}

impl One {
    fn stuff(&self) -> Option<Stuff> {
        let own = Stuff::new(&Constants::even(self.young, self.poisson), self.density)?;
        Some(own.growing(self.growth.map(|a| [a; 3])))
    }
}

/// What a cell is made of.
#[derive(Clone, Copy, Debug)]
pub(super) struct Both {
    pub solid: One,
    /// None: the gaps are empty.
    pub filler: Option<One>,
    /// W/(m K) of an empty gap.
    empty: f64,
}

/// How a library material passes heat at room temperature, along its X axis.
pub(in crate::forms) fn conductivity(m: &Material) -> Option<f64> {
    let own = m.full_data().conductivity_at(ROOM_TEMPERATURE).ok()?;
    Some(own[0])
}

/// The growth of a library material, 1/K; 0 says it is not known.
pub(in crate::forms) fn growth(m: &Material) -> Option<f64> {
    Some(m.thermal_expansion).filter(|a| *a != 0.0 && a.is_finite())
}

impl Both {
    pub(super) fn of(s: &Settings, solid: &Material, (young, poisson): (f64, f64)) -> Both {
        let known = |v: f64| Some(v).filter(|v| *v != 0.0);
        let filler = One {
            young: s.get("filler"),
            poisson: known(s.get("filler_poisson")).unwrap_or(poisson),
            density: s.get("filler_density"),
            growth: known(s.get("filler_growth")).map(|a| 1e-6 * a),
            conductivity: known(s.get("filler_conductivity")),
        };
        Both {
            solid: One {
                young,
                poisson,
                density: solid.density,
                growth: growth(solid),
                conductivity: conductivity(solid),
            },
            filler: (filler.young > 0.0).then_some(filler),
            empty: s.get("filler_conductivity"),
        }
    }

    pub(super) fn stuffs(&self) -> Stuffs {
        let gap = match self.filler {
            Some(f) => f.conductivity,
            None => Some(self.empty),
        };
        Stuffs {
            solid: isotropic(self.solid.young, self.solid.poisson),
            filler: self.filler.map(|f| isotropic(f.young, f.poisson)),
            conductivity: self.solid.conductivity.zip(gap).map(|(a, b)| [a, b]),
        }
    }

    pub(super) fn density(&self, share: f64) -> f64 {
        let gaps = self.filler.map_or(0.0, |f| f.density);
        share * self.solid.density + (1.0 - share) * gaps
    }

    /// What the gaps have of the stiffness of the solid, when that and nothing
    /// else tells them apart.
    pub(super) fn softer(&self) -> Option<f64> {
        match self.filler {
            Some(f) => {
                let is_alike = f.poisson == self.solid.poisson && f.young <= self.solid.young;
                is_alike.then_some(f.young / self.solid.young)
            }
            None => Some(0.0),
        }
    }

    /// The growth of a cell along its sides, 1/K. An empty one grows as its
    /// walls do.
    pub(super) fn grows(&self, cell: &CellStiffness) -> Option<[f64; 3]> {
        let Some(filler) = &self.filler else {
            return self.solid.growth.map(|a| [a; 3]);
        };
        let (a, b) = (self.solid.growth?, filler.growth?);
        if a == b {
            return Some([a; 3]);
        }
        let own = growth_of_two(&cell.stiffness, [&self.solid.stuff()?, &filler.stuff()?])?;
        Some([own[0], own[1], own[2]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_generate::{layered, Directions};

    /// Layers across Z: along them both are held to one length, across them
    /// each grows as it likes and is pressed thicker by the other.
    #[test]
    fn layers_grow_by_their_closed_form() {
        let one = |young: f64, growth: f64| One {
            young,
            poisson: 0.25,
            density: 1000.0,
            growth: Some(growth),
            conductivity: None,
        };
        let both = Both {
            solid: one(100.0, 10e-6),
            filler: Some(one(10.0, 100e-6)),
            empty: 0.0,
        };
        let c = layered(&isotropic(100.0, 0.25), 0.25, 0.1);
        let cell = CellStiffness {
            voxels: 24,
            share: 0.25,
            stiffness: c,
            along: Directions::of(&c).unwrap(),
            conductivity: None,
        };
        let [x, y, z] = both.grows(&cell).unwrap();
        // Of a layer held along itself: E / (1 - n) weighs its growth.
        let along = (0.25 * 100.0 * 10.0 + 0.75 * 10.0 * 100.0) / (0.25 * 100.0 + 0.75 * 10.0);
        assert!((1e6 * x - along).abs() < 1e-6 && (x - y).abs() < 1e-15);
        // Free growth through, and what the others press into it: 2 n / (1 - n).
        let through = |own: f64| own + 2.0 * 0.25 / 0.75 * (own - along);
        let across = 0.25 * through(10.0) + 0.75 * through(100.0);
        assert!((1e6 * z - across).abs() < 1e-6, "{z} for {across}");
        assert_eq!(both.softer(), Some(0.1));
    }
}
