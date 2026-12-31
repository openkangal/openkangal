// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cast and printed aluminium, magnesium and titanium of the built-in library
//! (docs/design/material-data.md).

use super::grade::{grade, Grade};
use crate::material::{Family, Material};
use crate::slot::Slot;

const FOUNDRY: &str = "Rio Tinto, Aluminium foundry alloys, table of typical mechanical properties";
const A356: &str = "Xometry, data sheet of A356";
const TITANIUM: &str =
    "NASA CR-123775 (1972), handbook of Ti-6Al-4V, tables and figures of chapters 7 and 9";
const PURE: &str = "Alleima, Carpenter and Ulbrich, data sheets of titanium grade 2";
const TITANIUM_LIFE: &str =
    "Fitted to the tests of NASA TN D-1574 (1963), table III, titanium 6Al-4V";
const AZ31: &str = "Smiths High Performance, data sheet of AZ31B";
const AZ31_PAGE: &str = "AZoM, page of extruded AZ31B; to be checked";

pub(super) fn materials() -> Vec<Material> {
    vec![
        alsi7mg(),
        alsi10mg_cast(),
        alsi9cu3(),
        alsi10mg_printed(),
        az91(),
        az31(),
        titanium_2(),
        titanium_5(),
        titanium_5_aged(),
    ]
}

fn metal(group: &str, name: &str, color: [u8; 3]) -> Grade {
    grade(Family::Metal, group, name, color)
}

fn alsi7mg() -> Material {
    metal(
        "Aluminium castings",
        "Aluminium AlSi7Mg0.3-T6, cast",
        [184, 188, 194],
    )
    .about("Sand casting, solution treated and aged; in a metal mould a little better")
    .also("EN AC-42100, A356.0")
    .from(A356)
    .density(2680.0)
    .young(72_400.0)
    .poisson(0.33)
    .expansion(21.5)
    .conductivity(152.0)
    .note("Middle of 149 to 155")
    .heat_capacity(963.0)
    .put(Slot::Resistivity, 0.0472)
    .note("From 36.5 % of the conductivity of copper, middle of 33 to 40")
    .put(Slot::MeltingTemperature, 557.0)
    .put(Slot::MeltingEnd, 613.0)
    .from(FOUNDRY)
    .usual(205.0, 275.0, "sand cast test bar; 145 in compression")
    .done()
}

fn alsi10mg_cast() -> Material {
    metal(
        "Aluminium castings",
        "Aluminium A360, die cast",
        [182, 186, 193],
    )
    .about("Pressure die casting AlSi10Mg for tight parts, as cast; pores lower the strength")
    .also("A360.2")
    .density(2680.0)
    .young(71_000.0)
    .poisson(0.33)
    .expansion(21.0)
    .conductivity(130.0)
    .heat_capacity(900.0)
    .from(FOUNDRY)
    .usual(165.0, 315.0, "die cast test bar")
    .done()
}

fn alsi9cu3() -> Material {
    metal(
        "Aluminium castings",
        "Aluminium AlSi9Cu3, die cast",
        [182, 186, 192],
    )
    .about("Pressure die casting; pores lower the strength. The American A380 is close to it")
    .also("EN AC-46000, 3.2163")
    .density(2750.0)
    .young(71_000.0)
    .poisson(0.33)
    .expansion(21.0)
    .conductivity(110.0)
    .heat_capacity(880.0)
    .usual(140.0, 240.0, "die cast")
    .done()
}

fn alsi10mg_printed() -> Material {
    metal("Aluminium castings", "Aluminium AlSi10Mg, printed", [176, 180, 187])
        .about("Powder bed fusion, as built; the strength depends on the machine, the direction and the heat treatment")
        .density(2670.0)
        .young(70_000.0)
        .poisson(0.33)
        .expansion(20.0)
        .conductivity(120.0)
        .heat_capacity(910.0)
        .usual(240.0, 400.0, "as built, across the build direction")
        .done()
}

fn az91() -> Material {
    metal("Magnesium alloys", "Magnesium AZ91D", [190, 190, 186])
        .about("Pressure die casting; the usual magnesium alloy for housings")
        .also("UNS M11916, EN-MC21120")
        .density(1810.0)
        .young(45_000.0)
        .poisson(0.35)
        .expansion(26.0)
        .conductivity(72.0)
        .heat_capacity(1020.0)
        .usual(150.0, 230.0, "die cast")
        .done()
}

fn az31() -> Material {
    metal("Magnesium alloys", "Magnesium AZ31B-H24", [194, 194, 190])
        .about("Sheet, cold rolled and partly annealed; along the rolling direction much weaker in compression than in tension")
        .also("UNS M11311")
        .from(AZ31_PAGE)
        .density(1770.0)
        .young(44_800.0)
        .poisson(0.35)
        .expansion(26.0)
        .conductivity(96.0)
        .unchecked()
        .heat_capacity(1020.0)
        .from(AZ31)
        .least(200.0, 270.0, "sheet of 0.5 to 6.3 mm; annealed 105 and 220")
        .done()
}

fn titanium_2() -> Material {
    metal("Titanium alloys", "Titanium grade 2", [152, 154, 162])
        .about("Commercially pure, annealed")
        .also("3.7035, UNS R50400")
        .from(PURE)
        .density(4510.0)
        .young(103_000.0)
        .usual_poisson(0.34)
        .expansion(8.6)
        .conductivity(21.8)
        .note("Some sheets print 16.4")
        .heat_capacity(523.0)
        .least(275.0, 345.0, "annealed, after ASTM B265")
        .done()
}

/// The values both conditions of the alloy have.
fn ti_6al_4v(name: &str) -> Grade {
    metal("Titanium alloys", name, [140, 142, 150])
        .from(TITANIUM)
        .density(4424.0)
        .young(113_800.0)
        .poisson(0.33)
        .expansion(8.8)
        .note("Mean from 0 to 100 \u{b0}C")
        .conductivity([(20.0, 6.4), (204.0, 8.9), (427.0, 11.9), (649.0, 15.0), (871.0, 18.0)])
        .note("Read from the figure, at 20 \u{b0}C continued; the text of the same handbook says 5.0 there")
        .heat_capacity([(38.0, 565.0), (204.0, 582.0), (427.0, 657.0), (649.0, 779.0), (871.0, 963.0)])
        .note("Read from the figure")
        .put(Slot::MeltingTemperature, 1621.0)
        .put(Slot::MeltingEnd, 1677.0)
        .put(Slot::Resistivity, 1.71)
        .note("At 20 \u{b0}C")
        .from("arXiv 2207.12259 (2022), table A.3 of a melting simulation; to be checked")
        .put(Slot::LatentHeat, 286_000.0)
        .from(TITANIUM)
}

fn titanium_5() -> Material {
    ti_6al_4v("Titanium Ti-6Al-4V")
        .about("Annealed")
        .also("grade 5, 3.7165, UNS R56400")
        .usual(882.0, 951.0, "annealed; ASTM B265 asks for 828 and 895")
        .done()
}

fn titanium_5_aged() -> Material {
    // Read from the figure, in % of the strength at room temperature.
    let share = |full: f64, all: [(f64, f64); 6]| all.map(|(t, k)| (t, (full * k).round() / 100.0));
    ti_6al_4v("Titanium Ti-6Al-4V, aged")
        .about("Solution treated and aged, with its strain life; thin sections only")
        .also("grade 5 STA, 3.7165, UNS R56400")
        .from("NASA TN D-1574 (1963), table II, and the figure of NASA CR-123775 over temperature")
        .yields(share(
            1186.0,
            [
                (20.0, 100.0),
                (93.0, 87.0),
                (204.0, 76.0),
                (316.0, 68.0),
                (427.0, 61.0),
                (538.0, 38.0),
            ],
        ))
        .note("Typical value, not guaranteed: thin bars; the fall with heat was read from a figure")
        .tensile(share(
            1234.0,
            [
                (20.0, 100.0),
                (93.0, 91.0),
                (204.0, 81.0),
                (316.0, 75.0),
                (427.0, 69.0),
                (538.0, 50.0),
            ],
        ))
        .note("Typical value, not guaranteed: thin bars; the fall with heat was read from a figure")
        .from(TITANIUM_LIFE)
        .strain_life([2054.0, -0.1056], [0.85, -0.69])
        .note("Tests from 6 to 70 200 cycles")
        .done()
}
