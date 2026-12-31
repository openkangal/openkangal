// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rubbers and laminates of the built-in library
//! (docs/design/material-data.md).

use super::grade::{grade, Grade};
use crate::material::{Family, Material};
use crate::sets::Rubber;
use crate::slot::Slot;
use crate::unit::Unit;
use crate::value::{Quality, Value};

const LAMINA: &str = "D. P. Garber, NASA CR-3592 (1982), table of lamina constants and table IV";
const TABLE: &str = "A. Tabiei, Composite Material Properties, table (2017)";
const AS_ACROSS: &str = "Taken as that across the fibres in the layer";
const AS_ALONG: &str = "Taken as that in the layer";
const FROM_YOUNG: &str =
    "One sixth of Young's modulus (Neo-Hooke, volume kept); example, to be checked";

pub(super) fn materials() -> Vec<Material> {
    let rubbers = RUBBERS.iter().map(rubber);
    let layered = [
        carbon_lamina(),
        glass_lamina(),
        carbon_quasi(),
        fr4(),
        cell(),
    ];
    rubbers.chain(layered).collect()
}

struct Soft {
    name: &'static str,
    about: &'static str,
    color: [u8; 3],
    density: f64,
    young: f64,
    /// 1e-6/K.
    expansion: f64,
    tensile: f64,
    conductivity: f64,
    heat_capacity: f64,
}

const RUBBERS: &[Soft] = &[
    Soft {
        name: "Rubber",
        about: "Natural rubber of medium hardness; the stiffness varies by a factor of ten between compounds",
        color: [45, 45, 45],
        density: 1150.0,
        young: 5.0,
        expansion: 200.0,
        tensile: 15.0,
        conductivity: 0.16,
        heat_capacity: 1900.0,
    },
    Soft {
        name: "NBR 70 Shore A",
        about: "Seals against oil and fuel, about -30 to 100 \u{b0}C",
        color: [38, 38, 40],
        density: 1250.0,
        young: 8.0,
        expansion: 170.0,
        tensile: 14.0,
        conductivity: 0.24,
        heat_capacity: 1900.0,
    },
    Soft {
        name: "EPDM 70 Shore A",
        about: "Seals against water, steam and weather, not against oil",
        color: [42, 42, 46],
        density: 1150.0,
        young: 7.0,
        expansion: 180.0,
        tensile: 12.0,
        conductivity: 0.25,
        heat_capacity: 2000.0,
    },
    Soft {
        name: "FKM 75 Shore A",
        about: "Seals against oil and heat up to about 200 \u{b0}C",
        color: [70, 50, 42],
        density: 1850.0,
        young: 10.0,
        expansion: 160.0,
        tensile: 12.0,
        conductivity: 0.2,
        heat_capacity: 1600.0,
    },
    Soft {
        name: "Silicone 50 Shore A",
        about: "Soft from cold to about 200 \u{b0}C, tears easily",
        color: [214, 120, 96],
        density: 1150.0,
        young: 2.5,
        expansion: 250.0,
        tensile: 8.0,
        conductivity: 0.2,
        heat_capacity: 1300.0,
    },
];

fn rubber(r: &Soft) -> Material {
    let c10 = (r.young / 6.0 * 100.0).round() / 100.0;
    let c10 = Value::constant(c10, Unit::MPa).sourced(Quality::Example, FROM_YOUNG);
    grade(Family::Other, "Elastomers", r.name, r.color)
        .about(&format!(
            "{}. Young's modulus for small strains only",
            r.about
        ))
        .example()
        .density(r.density)
        .young(r.young)
        .poisson(0.49)
        .expansion(r.expansion)
        .tensile(r.tensile)
        .conductivity(r.conductivity)
        .heat_capacity(r.heat_capacity)
        .with(|m| {
            m.rubber = Rubber {
                c10: Some(c10),
                ..Rubber::default()
            }
        })
        .done()
}

fn laminate(name: &str, color: [u8; 3]) -> Grade {
    grade(Family::Other, "Composites", name, color)
}

/// One direction of fibres: the values across them are the same in y and z,
/// so the shear in that plane follows from the other two.
fn across_shear(young: f64, poisson: f64) -> f64 {
    (young / (2.0 * (1.0 + poisson))).round()
}

fn carbon_lamina() -> Material {
    let across = 0.45;
    laminate("Carbon fibre, one direction", [46, 46, 52])
        .about("Epoxy with standard carbon fibres along material x, T300/5208")
        .from(LAMINA)
        .orthotropic(
            [129_400.0, 10_850.0, 10_850.0],
            [across, 0.314, 0.314],
            [across_shear(10_850.0, across), 5700.0, 5700.0],
        )
        .note("From the tension of layers at 45 degrees. The values through the thickness are taken as those across the fibres, Poisson's ratio yz 0.45 is assumed")
        .example()
        .density(1600.0)
        .expansion_axes([0.3, 28.0, 28.0])
        .conductivity_axes([5.0, 0.7, 0.7])
        .heat_capacity(900.0)
        .from(LAMINA)
        .put(Slot::TensileX, 1240.0)
        .put(Slot::TensileY, 38.0)
        .put(Slot::TensileZ, 38.0)
        .note(AS_ACROSS)
        .from(&format!("{TABLE}, Carbon T300 / Epoxy 5208"))
        .put(Slot::CompressiveX, 1500.0)
        .put(Slot::CompressiveY, 246.0)
        .put(Slot::CompressiveZ, 246.0)
        .note(AS_ACROSS)
        .put(Slot::ShearStrengthXy, 68.0)
        .put(Slot::ShearStrengthXz, 68.0)
        .note(AS_ALONG)
        .done()
}

fn glass_lamina() -> Material {
    let across = 0.4;
    laminate("Glass fibre, one direction", [196, 210, 186])
        .about("Epoxy with 60 % E-glass fibres along material x")
        .example()
        .density(2000.0)
        .orthotropic(
            [45_000.0, 12_000.0, 12_000.0],
            [across, 0.28, 0.28],
            [across_shear(12_000.0, across), 5000.0, 5000.0],
        )
        .expansion_axes([6.5, 25.0, 25.0])
        .conductivity_axes([1.0, 0.6, 0.6])
        .heat_capacity(900.0)
        .from(&format!(
            "{TABLE}, E-Glass / Epoxy LY556, of the same stiffness along the fibres"
        ))
        .put(Slot::TensileX, 1280.0)
        .put(Slot::TensileY, 40.0)
        .put(Slot::TensileZ, 40.0)
        .note(AS_ACROSS)
        .put(Slot::CompressiveX, 800.0)
        .put(Slot::CompressiveY, 145.0)
        .put(Slot::CompressiveZ, 145.0)
        .note(AS_ACROSS)
        .put(Slot::ShearStrengthXy, 73.0)
        .put(Slot::ShearStrengthXz, 73.0)
        .note(AS_ALONG)
        .done()
}

fn carbon_quasi() -> Material {
    laminate("Carbon fibre composite", [52, 52, 58])
        .about("Balanced laminate in its plane, treated as isotropic; the thickness direction is far weaker")
        .example()
        .density(1550.0)
        .young(70_000.0)
        .poisson(0.30)
        .expansion(2.0)
        .tensile(600.0)
        .done()
}

fn fr4() -> Material {
    laminate("FR-4 laminate", [92, 132, 76])
        .about("Circuit board in its plane, treated as isotropic; the thickness direction differs")
        .example()
        .density(1850.0)
        .young(22_000.0)
        .poisson(0.15)
        .expansion(15.0)
        .tensile(300.0)
        .conductivity(0.3)
        .heat_capacity(1100.0)
        .done()
}

/// Not for strength: only what a study of heat and a mass need.
fn cell() -> Material {
    grade(Family::Other, "Battery cells", "Lithium-ion cell", [70, 110, 150])
        .about(
            "A round cell as one body: heat goes across its winding, which conducts worst; along its axis it conducts far better, so a cell cooled at its ends is cooler than computed",
        )
        .from("18650 cell of 46 g, 56.3 J/K; Batteries 10 (2024) 248, table of the thermal model")
        .density(2600.0)
        .heat_capacity(1220.0)
        .from("Drake et al., across an 18650 cell, as told in the table of measured cells of TFAWS 2018, Radial Conductivity")
        .conductivity(0.2)
        .done()
}
