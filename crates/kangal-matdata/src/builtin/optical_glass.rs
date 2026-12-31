// SPDX-License-Identifier: AGPL-3.0-or-later
//! Glasses and crystals of lenses (docs/design/optics.md, "Glasses"). They
//! have the names `kangal_optics::glass` knows them by, so that a study of light
//! finds the index of a body by its material.

use super::grade::{grade, Grade};
use crate::material::{Family, Material};

const SCHOTT: &str = "Schott, data sheet in the list of optical glasses of 2017-01-20";
const COLOR: [u8; 3] = [206, 226, 236];

/// Name, density in kg/m³, expansion from -30 to 70 °C in 1e-6/K, both from
/// the list; Young's modulus in GPa and Poisson's ratio, to be checked.
type Row = (&'static str, f64, f64, f64, f64);

const GLASSES: &[Row] = &[
    ("N-BK7", 2510.0, 7.1, 82.0, 0.206),
    ("N-SK16", 3580.0, 6.3, 89.0, 0.264),
    ("N-LAK22", 3768.0, 6.6, 90.0, 0.266),
    ("N-BAF10", 3745.0, 6.18, 89.0, 0.271),
    ("F2", 3599.0, 8.2, 57.0, 0.22),
    ("N-F2", 2651.0, 7.84, 82.0, 0.228),
    ("N-SF5", 2858.0, 7.94, 87.0, 0.237),
    ("SF10", 4280.0, 7.5, 64.0, 0.232),
    ("N-SF11", 3224.0, 8.52, 92.0, 0.257),
    ("N-SF6", 3369.0, 9.03, 93.0, 0.262),
    ("N-LASF9", 4410.0, 7.37, 109.0, 0.286),
];

/// All of them to be checked.
const CRYSTALS: &[Row] = &[
    ("Fused silica", 2200.0, 0.52, 72.7, 0.16),
    ("Calcium fluoride", 3180.0, 18.9, 75.8, 0.26),
    ("Magnesium fluoride", 3180.0, 13.7, 138.0, 0.27),
    ("Sapphire", 3980.0, 5.3, 400.0, 0.27),
];

fn lens(name: &str) -> Grade {
    grade(Family::Other, "Optical glass", name, COLOR)
        .about("For lenses; the strength depends on the surface and the duration of the load")
}

fn stiff(g: Grade, young: f64, poisson: f64) -> Material {
    g.unchecked().young(1000.0 * young).poisson(poisson).done()
}

pub(super) fn materials() -> Vec<Material> {
    let glasses = GLASSES.iter().map(|&(name, density, expansion, e, nu)| {
        let g = lens(name).from(SCHOTT).density(density);
        stiff(g.expansion(expansion).note("From -30 to 70 \u{b0}C"), e, nu)
    });
    let crystals = CRYSTALS.iter().map(|&(name, density, expansion, e, nu)| {
        stiff(lens(name).density(density).expansion(expansion), e, nu)
    });
    glasses.chain(crystals).collect()
}
