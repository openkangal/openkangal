// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plastics as printed, of the built-in library
//! (docs/design/material-data.md). The model has one strength for all
//! directions: it is that along the layers, and what remains across them is
//! said in its note and in the description.

use super::grade::{grade, Grade};
use crate::material::{Family, Material};
use crate::slot::Slot;

const SHEET: &str =
    "BASF 3D Printing Solutions, comparison of Innofil3D and Ultrafuse filaments, table";
const PETG: &str = "Prusa Polymers, data sheet of Prusament PETG, table";
const PA2200: &str = "EOS, data sheet of PA 2200";
const POLYMAKER: &str = "Polymaker, technical data at a glance, table";

/// Plastics have no clear start of yielding: as usual the highest stress of
/// the tensile test counts as the yield strength.
const TOP: &str = "Highest stress of the tensile test";

/// A filament as printed solid: values along the layers, and across them.
struct Filament {
    name: &'static str,
    about: &'static str,
    color: [u8; 3],
    source: &'static str,
    density: f64,
    young: [f64; 2],
    poisson: f64,
    strength: [f64; 2],
    /// 1e-6/K, W/(m·K), J/(kg·K): not in these sheets.
    heat: [f64; 3],
}

const FILAMENTS: &[Filament] = &[
    Filament {
        name: "PLA",
        about: "Stiff and easy to print; softens from about 55 \u{b0}C",
        color: [240, 240, 236],
        source: SHEET,
        density: 1260.0,
        young: [2852.0, 3150.0],
        poisson: 0.36,
        strength: [38.1, 28.8],
        heat: [68.0, 0.13, 1800.0],
    },
    Filament {
        name: "PETG",
        about: "Tougher than PLA, up to about 65 \u{b0}C",
        color: [208, 224, 236],
        source: PETG,
        density: 1270.0,
        young: [1500.0, 1400.0],
        poisson: 0.38,
        strength: [47.0, 30.0],
        heat: [68.0, 0.2, 1200.0],
    },
    Filament {
        name: "ABS, printed",
        about: "Heat resistant and tough, warps; needs a warm chamber",
        color: [230, 224, 208],
        source: SHEET,
        density: 1040.0,
        young: [2030.0, 1358.0],
        poisson: 0.35,
        strength: [29.3, 6.5],
        heat: [90.0, 0.17, 1400.0],
    },
    Filament {
        name: "ASA",
        about: "Like ABS, resists sunlight",
        color: [226, 222, 212],
        source: SHEET,
        density: 1070.0,
        young: [1370.0, 1367.0],
        poisson: 0.36,
        strength: [26.8, 12.4],
        heat: [95.0, 0.17, 1300.0],
    },
    Filament {
        name: "PA, printed",
        about: "Copolyamide, dry; tough and sliding, moisture softens it",
        color: [236, 234, 224],
        source: SHEET,
        density: 1120.0,
        young: [2419.0, 2149.0],
        poisson: 0.39,
        strength: [61.4, 16.4],
        heat: [100.0, 0.25, 1700.0],
    },
    Filament {
        name: "PP, printed",
        about: "Soft and tough, sticks only to PP",
        color: [234, 236, 230],
        source: SHEET,
        density: 900.0,
        young: [470.0, 554.0],
        poisson: 0.42,
        strength: [11.9, 8.9],
        heat: [150.0, 0.22, 1700.0],
    },
    Filament {
        name: "PP-GF30, printed",
        about: "PP with 30 % glass fibre, which lies along the paths",
        color: [84, 86, 88],
        source: SHEET,
        density: 1070.0,
        young: [3000.0, 1980.0],
        poisson: 0.36,
        strength: [35.3, 14.6],
        heat: [60.0, 0.25, 1500.0],
    },
];

pub(super) fn materials() -> Vec<Material> {
    let mut all: Vec<Material> = FILAMENTS.iter().map(printed).collect();
    all.extend([pc(), pa12(), resin(), tpu()]);
    all
}

fn plastic(name: &str, color: [u8; 3]) -> Grade {
    grade(Family::Plastic, "Plastics, printed", name, color)
}

fn printed(f: &Filament) -> Material {
    let ([along, across], [strong, weak]) = (f.young, f.strength);
    let share = (100.0 * weak / strong).round();
    let [expansion, conductivity, heat_capacity] = f.heat;
    plastic(f.name, f.color)
        .about(&format!(
            "{}. Printed solid; across the layers only {weak} MPa, {share} % of the strength given",
            f.about
        ))
        .from(f.source)
        .density(f.density)
        .young(along)
        .note(&format!("Along the layers; across them {across}"))
        .usual_poisson(f.poisson)
        .yields(strong)
        .note(&format!("{TOP}, along the layers; across them {weak}"))
        .unchecked()
        .expansion(expansion)
        .conductivity(conductivity)
        .heat_capacity(heat_capacity)
        .done()
}

fn pc() -> Material {
    plastic("PC, printed", [218, 224, 230])
        .about("Strong and heat resistant; printed solid. Between the layers clearly weaker, by how much is not known here")
        .from(POLYMAKER)
        .density(1190.0)
        .yields(69.1)
        .note(&format!("{TOP}, along the layers"))
        .unchecked()
        .young(2300.0)
        .poisson(0.37)
        .expansion(65.0)
        .conductivity(0.2)
        .heat_capacity(1200.0)
        .done()
}

fn pa12() -> Material {
    plastic("PA12 (SLS)", [238, 238, 232])
        .about("Laser sintered powder; the strength is nearly the same in every direction")
        .from(PA2200)
        .density(930.0)
        .young(1700.0)
        .usual_poisson(0.39)
        .yields(48.0)
        .note(TOP)
        .put(Slot::HardnessShoreD, 75.0)
        .put(Slot::MeltingTemperature, 172.0)
        .unchecked()
        .expansion(110.0)
        .done()
}

fn resin() -> Material {
    plastic("Photopolymer resin", [222, 220, 200])
        .about("Printed and cured; differs widely between resins")
        .example()
        .density(1180.0)
        .young(2500.0)
        .poisson(0.35)
        .expansion(80.0)
        .yields(55.0)
        .done()
}

fn tpu() -> Material {
    plastic("TPU 95A", [60, 62, 66])
        .about("Flexible, hardness 95 Shore A; Young's modulus for small strains only")
        .example()
        .density(1210.0)
        .young(50.0)
        .poisson(0.48)
        .expansion(150.0)
        .conductivity(0.2)
        .heat_capacity(1700.0)
        .tensile(45.0)
        .done()
}
