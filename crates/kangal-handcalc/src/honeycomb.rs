// SPDX-License-Identifier: AGPL-3.0-or-later
//! A honeycomb of thin foil as one even solid (Gibson and Ashby, "Cellular
//! Solids", 2nd edition 1997, chapter 4; the bounds of its shear stiffness
//! along the ribbon after Kelsey, Gellatly and Clark 1958).
//!
//! z goes along the cells; y along the ribbon, the walls two sheets share; x
//! across it. The hexagons are regular.

/// A honeycomb core.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Honeycomb {
    /// Of the foil, mm.
    pub foil: f64,
    /// From wall to opposite wall, mm.
    pub cell: f64,
    /// Every third wall is two foils thick: sheets glued in stripes and
    /// pulled apart. Else all are one.
    pub doubled: bool,
}

/// Its constants: moduli in the unit of that of the foil.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Core {
    /// The part of it that is foil.
    pub share: f64,
    pub young: [f64; 3],
    /// `yz, xz, xy`.
    pub poisson: [f64; 3],
    /// `yz, xz, xy`; along the ribbon the lower bound.
    pub shear: [f64; 3],
    /// The upper bound along the ribbon.
    pub shear_most: f64,
}

/// The foil may be so thick over the side of a cell: the walls are bent as
/// slender beams.
pub const THICKEST: f64 = 0.2;

impl Honeycomb {
    /// The foil over the side of a hexagon.
    pub fn slender(&self) -> f64 {
        self.foil * 3f64.sqrt() / self.cell
    }

    /// The constants with foil of these; none: the walls are not thin, or a
    /// value is not possible.
    pub fn core(&self, young: f64, poisson: f64) -> Option<Core> {
        let t = self.slender();
        let sound = young > 0.0 && poisson > -1.0 && poisson < 0.5;
        if !sound || !(t > 0.0 && t <= THICKEST) {
            return None;
        }
        let (sin, cos) = (0.5, 0.75f64.sqrt());
        // How thick the shared walls are, in foils.
        let n: f64 = if self.doubled { 2.0 } else { 1.0 };
        let share = t * (n + 2.0) / (2.0 * (1.0 + sin) * cos);
        // Only the leaning walls bend under a pull in the plane.
        let bends = young * t.powi(3);
        let across = bends * cos / ((1.0 + sin) * sin * sin);
        let along = bends * (1.0 + sin) / cos.powi(3);
        // Under shear the shared walls bend too.
        let slides = bends * (1.0 + sin) / ((1.0 + 2.0 / n.powi(3)) * cos);
        let upright = share * young;
        let g = 0.5 * young / (1.0 + poisson) * t;
        Some(Core {
            share,
            young: [across, along, upright],
            // Pulled in the plane it hardly gets lower.
            poisson: [
                poisson * along / upright,
                poisson * across / upright,
                cos * cos / ((1.0 + sin) * sin),
            ],
            shear: [
                g * (1.0 + sin) / ((1.0 + 2.0 / n) * cos),
                g * cos / (1.0 + sin),
                slides,
            ],
            shear_most: g * (n + 2.0 * sin * sin) / (2.0 * (1.0 + sin) * cos),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers the book gives for regular hexagons of one foil.
    #[test]
    fn a_regular_honeycomb_has_the_factors_of_the_book() {
        let own = Honeycomb {
            foil: 0.05,
            cell: 0.5 * 3f64.sqrt() * 2.0,
            doubled: false,
        };
        let t = own.slender();
        assert!((t - 0.05).abs() < 1e-12);
        let c = own.core(1000.0, 0.3).unwrap();
        let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 2e-3, "{a} for {b}");
        near(c.share, 1.155 * t);
        near(c.young[0], 2.309 * 1000.0 * t.powi(3));
        near(c.young[1], 2.309 * 1000.0 * t.powi(3));
        near(c.young[2], 1.155 * 1000.0 * t);
        near(c.poisson[2], 1.0);
        near(c.shear[2], 0.577 * 1000.0 * t.powi(3));
        let g = 1000.0 / 2.6;
        near(c.shear[0], 0.577 * g * t);
        near(c.shear[1], 0.577 * g * t);
        near(c.shear_most, c.shear[0]);
    }

    /// With glued walls twice as thick it weighs 4/3 as much, and the shear
    /// along the ribbon lies between 1.5 and 5/3 times that across it.
    #[test]
    fn the_shared_walls_carry_shear_along_the_ribbon() {
        let of = |doubled| {
            let own = Honeycomb {
                foil: 0.0254,
                cell: 4.8,
                doubled,
            };
            own.core(70_000.0, 0.33).unwrap()
        };
        let (one, two) = (of(false), of(true));
        assert!((two.share / one.share - 4.0 / 3.0).abs() < 1e-12);
        assert!((two.shear[0] / two.shear[1] - 1.5).abs() < 1e-12);
        assert!((two.shear_most / two.shear[1] - 5.0 / 3.0).abs() < 1e-12);
        assert_eq!(one.young[..2], two.young[..2]);
    }

    #[test]
    fn thick_walls_are_refused() {
        let own = Honeycomb {
            foil: 1.0,
            cell: 5.0,
            doubled: true,
        };
        assert!(own.core(1000.0, 0.3).is_none());
    }
}
