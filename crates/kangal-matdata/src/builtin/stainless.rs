// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stainless steels of the built-in library (docs/design/material-data.md).

use super::grade::{grade, Grade};
use crate::material::{Family, Material};
use crate::slot::Slot;

const HANDBOOK: &str =
    "Outokumpu, Steel Grades, Properties and Global Standards, tables 6, 8, 9, 12 and 13";
const RADIATION: &str = "NASA RP-1121 (1984), table of metals";
const MELTING: &str =
    "Princeton Plasma Physics Laboratory, ARIES properties, table of 316 after Goodfellow (1993)";
const LATENT: &str = "arXiv 2207.12259 (2022), table A.4 of a melting simulation; to be checked";
const FATIGUE: &str =
    "Fitted to the tests of NASA TN D-1574 (1963), table III, AISI 304 ELC annealed";

/// The values of the handbook for one grade.
struct Steel {
    name: &'static str,
    about: &'static str,
    also: &'static str,
    color: [u8; 3],
    /// g/cm³.
    density: f64,
    /// GPa at 20 and 400 °C.
    young: [f64; 2],
    /// Mean from 20 °C to 100 and to 400 °C, 1e-6/K.
    expansion: [f64; 2],
    /// W/(m·K) at 20 and 400 °C.
    conductivity: [f64; 2],
    heat_capacity: f64,
    /// Ω·mm²/m at 20 °C.
    resistivity: f64,
    /// Smallest 0.2 % proof stress at 20, 100, 200 and 400 °C, MPa; as many
    /// as are given.
    yields: &'static [f64],
    tensile: f64,
}

const AUSTENITIC: &str = "Austenitic, solution annealed; not magnetic, work hardens strongly";

const STEELS: &[Steel] = &[
    Steel {
        name: "Stainless steel 304",
        about: AUSTENITIC,
        also: "1.4301, X5CrNi18-10, AISI 304, UNS S30400, SUS304",
        color: [200, 204, 208],
        density: 7.9,
        young: [200.0, 172.0],
        expansion: [16.0, 17.5],
        conductivity: [15.0, 20.0],
        heat_capacity: 500.0,
        resistivity: 0.73,
        yields: &[210.0, 157.0, 127.0, 98.0],
        tensile: 520.0,
    },
    Steel {
        name: "Stainless steel 304L",
        about: "Austenitic with little carbon for welding, solution annealed",
        also: "1.4307, X2CrNi18-9, AISI 304L, UNS S30403, SUS304L",
        color: [202, 206, 210],
        density: 7.9,
        young: [200.0, 172.0],
        expansion: [16.0, 18.0],
        conductivity: [15.0, 20.0],
        heat_capacity: 500.0,
        resistivity: 0.73,
        yields: &[200.0, 147.0, 118.0, 89.0],
        tensile: 500.0,
    },
    Steel {
        name: "Stainless steel 316",
        about: AUSTENITIC,
        also: "1.4401, X5CrNiMo17-12-2, AISI 316, UNS S31600, SUS316",
        color: [193, 198, 203],
        density: 8.0,
        young: [200.0, 172.0],
        expansion: [16.0, 17.5],
        conductivity: [15.0, 20.0],
        heat_capacity: 500.0,
        resistivity: 0.75,
        yields: &[220.0, 177.0, 147.0, 115.0],
        tensile: 520.0,
    },
    Steel {
        name: "Stainless steel 316L",
        about: "Austenitic with molybdenum and little carbon, solution annealed",
        also: "1.4404, X2CrNiMo17-12-2, AISI 316L, UNS S31603, SUS316L",
        color: [195, 200, 205],
        density: 8.0,
        young: [200.0, 172.0],
        expansion: [16.0, 17.5],
        conductivity: [15.0, 20.0],
        heat_capacity: 500.0,
        resistivity: 0.75,
        yields: &[220.0, 166.0, 137.0, 108.0],
        tensile: 520.0,
    },
    Steel {
        name: "Stainless steel 316Ti",
        about: "Austenitic, stabilised with titanium, solution annealed",
        also: "1.4571, X6CrNiMoTi17-12-2, AISI 316Ti, UNS S31635",
        color: [194, 199, 204],
        density: 8.0,
        young: [200.0, 172.0],
        expansion: [16.5, 18.5],
        conductivity: [15.0, 20.0],
        heat_capacity: 500.0,
        resistivity: 0.75,
        yields: &[220.0, 185.0, 167.0, 135.0],
        tensile: 520.0,
    },
    Steel {
        name: "Stainless steel 321",
        about: "Austenitic, stabilised with titanium for heat, solution annealed",
        also: "1.4541, X6CrNiTi18-10, AISI 321, UNS S32100, SUS321",
        color: [199, 202, 206],
        density: 7.9,
        young: [200.0, 172.0],
        expansion: [16.0, 17.5],
        conductivity: [15.0, 20.0],
        heat_capacity: 500.0,
        resistivity: 0.73,
        yields: &[200.0, 176.0, 157.0, 125.0],
        tensile: 500.0,
    },
    Steel {
        name: "Stainless steel 303",
        about: "Austenitic with sulphur for turned parts; resists corrosion less than 304",
        also: "1.4305, X8CrNiS18-9, AISI 303, UNS S30300, SUS303",
        color: [198, 201, 204],
        density: 7.9,
        young: [200.0, 172.0],
        expansion: [16.0, 17.5],
        conductivity: [15.0, 20.0],
        heat_capacity: 500.0,
        resistivity: 0.73,
        yields: &[190.0],
        tensile: 500.0,
    },
    Steel {
        name: "Stainless steel 301",
        about: "Austenitic for springs, here solution annealed; cold rolled several times stronger",
        also: "1.4310, X10CrNi18-8, AISI 301, UNS S30100",
        color: [196, 200, 205],
        density: 7.9,
        young: [200.0, 172.0],
        expansion: [16.0, 18.0],
        conductivity: [15.0, 20.0],
        heat_capacity: 500.0,
        resistivity: 0.73,
        yields: &[250.0, 210.0, 190.0],
        tensile: 600.0,
    },
    Steel {
        name: "Stainless steel 904L",
        about: "Austenitic with much nickel and molybdenum, for acids",
        also: "1.4539, X1NiCrMoCu25-20-5, UNS N08904",
        color: [190, 194, 200],
        density: 8.0,
        young: [195.0, 166.0],
        expansion: [15.8, 16.9],
        conductivity: [12.0, 18.0],
        heat_capacity: 450.0,
        resistivity: 1.00,
        yields: &[220.0],
        tensile: 520.0,
    },
    Steel {
        name: "Stainless steel 2205",
        about: "Duplex, solution annealed; not for long times above about 250 \u{b0}C",
        also: "1.4462, X2CrNiMoN22-5-3, UNS S32205",
        color: [188, 193, 199],
        density: 7.8,
        young: [200.0, 172.0],
        expansion: [13.0, 14.5],
        conductivity: [15.0, 20.0],
        heat_capacity: 500.0,
        resistivity: 0.80,
        yields: &[460.0, 360.0, 315.0],
        tensile: 640.0,
    },
    Steel {
        name: "Stainless steel 2507",
        about: "Super duplex, solution annealed; not for long times above about 250 \u{b0}C",
        also: "1.4410, X2CrNiMoN25-7-4, UNS S32750",
        color: [184, 189, 196],
        density: 7.8,
        young: [200.0, 172.0],
        expansion: [13.0, 14.5],
        conductivity: [15.0, 20.0],
        heat_capacity: 500.0,
        resistivity: 0.80,
        yields: &[530.0, 450.0, 400.0],
        tensile: 730.0,
    },
    Steel {
        name: "Stainless steel 430",
        about: "Ferritic, annealed; magnetic",
        also: "1.4016, X6Cr17, AISI 430, UNS S43000, SUS430",
        color: [186, 190, 194],
        density: 7.7,
        young: [220.0, 195.0],
        expansion: [10.3, 11.1],
        conductivity: [25.0, 25.0],
        heat_capacity: 460.0,
        resistivity: 0.60,
        yields: &[260.0, 220.0, 210.0, 190.0],
        tensile: 450.0,
    },
    Steel {
        name: "Stainless steel 410",
        about: "Martensitic, quenched and tempered to 650 MPa",
        also: "1.4006, X12Cr13, AISI 410, UNS S41000, SUS410",
        color: [178, 183, 189],
        density: 7.7,
        young: [215.0, 190.0],
        expansion: [10.5, 12.0],
        conductivity: [30.0, 25.0],
        heat_capacity: 460.0,
        resistivity: 0.60,
        yields: &[450.0, 420.0, 400.0, 305.0],
        tensile: 650.0,
    },
    Steel {
        name: "Stainless steel 420",
        about: "Martensitic, quenched and tempered to 650 MPa; knives and shafts are harder",
        also: "1.4021, X20Cr13, AISI 420, UNS S42000, SUS420J1",
        color: [176, 181, 188],
        density: 7.7,
        young: [215.0, 190.0],
        expansion: [10.5, 12.0],
        conductivity: [30.0, 25.0],
        heat_capacity: 460.0,
        resistivity: 0.60,
        yields: &[450.0, 420.0, 400.0, 305.0],
        tensile: 650.0,
    },
];

pub(super) fn materials() -> Vec<Material> {
    let mut all: Vec<Material> = STEELS.iter().map(|s| written(s).done()).collect();
    all.push(hardened_17_4());
    all
}

/// The emissivity of a machined surface.
fn radiates(grade: Grade) -> Grade {
    (grade.from(RADIATION).put(Slot::Emissivity, 0.14))
        .note("Machined at room temperature; polished 0.11, sand blasted 0.38, painted about 0.9")
}

fn written(s: &Steel) -> Grade {
    let ends = |v: [f64; 2], unit: f64| [(20.0, v[0] * unit), (400.0, v[1] * unit)];
    let [near, far] = s.expansion;
    let hot = [20.0, 100.0, 200.0, 400.0];
    let yields: Vec<(f64, f64)> = hot.into_iter().zip(s.yields.iter().copied()).collect();
    let g = grade(Family::Metal, "Stainless steels", s.name, s.color)
        .about(s.about)
        .also(s.also)
        .from(HANDBOOK)
        .density(s.density * 1000.0)
        .young(ends(s.young, 1000.0))
        .note(match s.expansion[0] > 15.0 {
            true => "American data sheets of austenitic grades give 193 GPa",
            false => "",
        })
        .usual_poisson(0.3)
        .expansion([(20.0, near), (100.0, near), (400.0, far)])
        .note(match s.name {
            "Stainless steel 304" | "Stainless steel 304L" => {
                "American data sheets give 17.3 up to 100 \u{b0}C"
            }
            _ => "",
        })
        .conductivity(ends(s.conductivity, 1.0))
        .heat_capacity(s.heat_capacity)
        .put(Slot::Resistivity, s.resistivity)
        .note("At room temperature")
        .tensile(s.tensile)
        .note("Smallest value: solution annealed or as described, at room temperature");
    let g = match yields[..] {
        [(_, one)] => g.yields(one),
        _ => g.yields(&yields[..]),
    };
    let form = match s.name {
        "Stainless steel 304" => {
            ". Hot rolled plate, as in EN 1993-1-4, table 2.1; cold rolled strip 230, bars 190"
        }
        "Stainless steel 316" | "Stainless steel 316L" => {
            ". Hot rolled plate, as in EN 1993-1-4, table 2.1; cold rolled strip 240, bars 200"
        }
        "Stainless steel 430" => {
            ". Cold rolled strip, as in EN 1993-1-4, table 2.1; hot rolled 240"
        }
        _ => "",
    };
    let g = radiates(g.note(&format!(
        "Smallest value: solution annealed or as described{form}"
    )));
    match s.name {
        "Stainless steel 304L" => (g.from(FATIGUE))
            .strain_life([2257.0, -0.145], [0.101, -0.38])
            .note("13 tests from 25 to 932 000 cycles; the plastic strains scatter by a factor of 1.7"),
        "Stainless steel 316" | "Stainless steel 316L" => (g.from(MELTING))
            .put(Slot::MeltingTemperature, 1370.0)
            .put(Slot::MeltingEnd, 1400.0)
            .from(LATENT)
            .put(Slot::LatentHeat, 260_000.0),
        _ => g,
    }
}

fn hardened_17_4() -> Material {
    let g = grade(
        Family::Metal,
        "Stainless steels",
        "Stainless steel 17-4 PH, H900",
        [180, 185, 192],
    )
    .about("Martensitic, precipitation hardened at 480 \u{b0}C")
    .also("1.4542, X5CrNiCuNb16-4, AISI 630, UNS S17400, SUS630")
    .from(HANDBOOK)
    .density(7800.0)
    .young([(20.0, 200_000.0), (400.0, 170_000.0)])
    .usual_poisson(0.3)
    .expansion(10.9)
    .conductivity(16.0)
    .heat_capacity(500.0)
    .put(Slot::Resistivity, 0.71)
    .note("At room temperature")
    .from("Tables of producers for the condition H900 after ASTM A564")
    .least(1170.0, 1310.0, "condition H900");
    radiates(g).done()
}
