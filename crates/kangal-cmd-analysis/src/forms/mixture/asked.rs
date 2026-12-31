// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of the study as the formulas take them.

use super::{impossible, refuse};
use crate::analysis::Settings;
use kangal_analysis::AnalysisError;
use kangal_mixture::{by_volume, Cloth, Constants, Inclusions, Lying, Matrix6, Stuff};
use std::f64::consts::SQRT_2;

/// Standard carbon fibre: `E1, E2, n12, G12, G23`, MPa, and kg/m³.
const CARBON: ([f64; 5], f64) = ([230_000.0, 15_000.0, 0.2, 20_000.0, 5800.0], 1780.0);
/// E glass: E, Poisson's ratio, kg/m³, 1/K, W/(m K).
const GLASS: [f64; 5] = [72_000.0, 0.22, 2540.0, 5e-6, 1.0];

pub(super) fn fibre(s: &Settings) -> Result<Stuff, AnalysisError> {
    let own = match s.chosen("fibre") {
        "carbon" => Stuff::new(&Constants::round(CARBON.0), CARBON.1),
        "typed" => {
            let five = ["young_1", "young_2", "poisson", "shear_12", "shear_23"];
            let own = Stuff::new(
                &Constants::round(five.map(|id| s.get(id))),
                s.get("density"),
            );
            let [a, b] = ["growth_1", "growth_2"].map(|id| 1e-6 * s.get(id));
            let [k, l] = ["conductivity_1", "conductivity_2"].map(|id| s.get(id));
            own.map(|o| o.growing(Some([a, b, b])).conducting(Some([k, l, l])))
        }
        _ => {
            let [young, poisson, density, a, k] = GLASS;
            let own = Stuff::new(&Constants::even(young, poisson), density);
            own.map(|o| o.growing(Some([a; 3])).conducting(Some([k; 3])))
        }
    };
    own.ok_or_else(impossible)
}

/// The share by volume, with the densities of fibre and resin.
fn share(s: &Settings, densities: [f64; 2]) -> f64 {
    let own = 0.01 * s.get("share");
    match s.chosen("share_by") {
        "mass" => by_volume(own, densities),
        _ => own,
    }
}

pub(super) fn inclusions(s: &Settings, densities: [f64; 2]) -> Inclusions {
    let slender = match s.chosen("long") {
        "endless" => f64::INFINITY,
        _ => s.get("slender"),
    };
    let share = share(s, densities);
    Inclusions { share, slender }
}

/// Percent along X and Y; the rest lies along Z.
pub(super) fn table(x: f64, y: f64) -> Lying {
    let (x, y) = (0.01 * x, 0.01 * y);
    Lying::along([x, y, (1.0 - x - y).max(0.0)])
}

pub(super) fn lying(s: &Settings) -> Result<Lying, AnalysisError> {
    match s.chosen("lie") {
        "every_way" => Ok(Lying::EVERY_WAY),
        "table" => {
            let (x, y) = (s.get("lie_x"), s.get("lie_y"));
            if x + y > 100.0 + 1e-9 {
                return Err(refuse(
                    "more than all of the fibres lie along X and Y: the two parts make 100 % at \
                     most",
                ));
            }
            Ok(table(x, y))
        }
        _ => Ok(Lying::ONE_WAY),
    }
}

pub(super) fn cloth(s: &Settings, densities: [f64; 2]) -> Cloth {
    Cloth {
        share: share(s, densities),
        in_bundle: 0.01 * s.get("in_bundle"),
        warp: 0.01 * s.get("warp"),
        wave: s.get("wave"),
        closed: s.get("closed"),
    }
}

/// A stiffness whose shear strains are angles, as `kangal_mixture` writes it.
pub(super) fn from_angles(c: &Matrix6) -> Matrix6 {
    let by = |i: usize| if i < 3 { 1.0 } else { SQRT_2 };
    let mut out = *c;
    for (r, row) in out.iter_mut().enumerate() {
        for (c, v) in row.iter_mut().enumerate() {
            *v *= by(r) * by(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, MIXTURE};

    fn with(set: &[(&str, f64)]) -> Settings {
        let usual = Filled::usual(&MIXTURE);
        let all = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        all.settings
    }

    /// What stands in the dialog to begin with is the glass of the list.
    #[test]
    fn the_typed_fibre_begins_as_glass() {
        let [glass, typed] = [0.0, 2.0].map(|n| fibre(&with(&[("fibre", n)])).unwrap());
        let both = glass.constants().unwrap().five();
        let both = both.into_iter().zip(typed.constants().unwrap().five());
        for (a, b) in both {
            assert!((a / b - 1.0).abs() < 1e-4, "{a} {b}");
        }
        assert_eq!(glass.density, typed.density);
        let [listed, typed] = [glass, typed].map(|f| f.growth.unwrap());
        for (a, b) in listed.into_iter().zip(typed) {
            assert!((a - b).abs() < 1e-18, "{a} {b}");
        }
        let carbon = fibre(&with(&[("fibre", 1.0)])).unwrap();
        assert_eq!(carbon.growth, None);
        assert!(fibre(&with(&[("fibre", 2.0), ("shear_23", 10_000.0)])).is_err());
    }

    #[test]
    fn a_share_by_mass_is_turned_into_volume() {
        let s = with(&[("share", 30.0), ("share_by", 1.0)]);
        let own = inclusions(&s, [2540.0, 1140.0]);
        assert!((own.share - 0.1613).abs() < 1e-4 && own.slender == 20.0);
        assert!(lying(&with(&[("lie", 2.0), ("lie_y", 40.0)])).is_err());
        let own = lying(&with(&[("lie", 2.0)])).unwrap();
        assert!((own.table[2][2] - 0.1).abs() < 1e-12);
    }
}
