// SPDX-License-Identifier: AGPL-3.0-or-later
//! Glass, ceramics and concrete of the built-in library
//! (docs/design/material-data.md).
//!
//! Brittle materials have no yield strength here: what they bear in tension
//! depends on the size and surface of the part more than on the grade.

use super::grade::{grade, Grade};
use crate::material::{Family, Material};
use crate::slot::Slot;

const KYOCERA: &str = "Kyocera, table of fine ceramics, characteristic values";
const COHERENT: &str = "Coherent, table of reaction bonded ceramics";
const SCHOTT: &str = "Schott, data sheet of Borofloat 33";
pub(super) const ICE: &str = "NASA CR-61363 (1972), Phase Change Materials Handbook, table 5-27";
/// J/kg.
pub(super) const ICE_LATENT: f64 = 333_400.0;
const CONCRETE: &str = "EN 1992-1-1:2004, table 3.1 and 3.1.3";

pub(super) fn materials() -> Vec<Material> {
    let mut all = vec![glass(), borosilicate(), ice()];
    all.extend(CERAMICS.iter().map(ceramic));
    all.extend(CONCRETES.iter().map(concrete));
    all
}

fn other(group: &str, name: &str, color: [u8; 3]) -> Grade {
    grade(Family::Other, group, name, color)
}

const SURFACE: &str = "the strength depends on the surface and the duration of the load";

fn glass() -> Material {
    other("Glass", "Glass", [198, 224, 230])
        .about(&format!("Soda-lime float glass; {SURFACE}"))
        .density(2500.0)
        .young(72_000.0)
        .poisson(0.22)
        .expansion(9.0)
        .conductivity(1.0)
        .heat_capacity(800.0)
        .example()
        .tensile(40.0)
        .done()
}

/// The frozen state of the fluid "Water".
fn ice() -> Material {
    other("Ice", "Ice", [214, 234, 244])
        .about(
            "Frozen water at 0 \u{b0}C, for studies of heat; it creeps under any load that stays",
        )
        .from(ICE)
        .density(916.8)
        .conductivity(2.2)
        .heat_capacity(2040.0)
        .put(Slot::MeltingTemperature, 0.0)
        .put(Slot::MeltingEnd, 0.0)
        .put(Slot::LatentHeat, ICE_LATENT)
        .example()
        .young(9000.0)
        .poisson(0.33)
        .done()
}

fn borosilicate() -> Material {
    other("Glass", "Borosilicate glass", [206, 228, 230])
        .about(&format!("Low expansion; {SURFACE}"))
        .from(SCHOTT)
        .density(2230.0)
        .young(64_000.0)
        .poisson(0.2)
        .expansion(3.25)
        .note("Mean from 20 to 300 \u{b0}C")
        .conductivity(1.2)
        .note("At 90 \u{b0}C")
        .heat_capacity(830.0)
        .put(Slot::ServiceTemperature, 450.0)
        .done()
}

/// The values of the maker's table for one ceramic.
struct Ceramic {
    name: &'static str,
    about: &'static str,
    color: [u8; 3],
    density: f64,
    /// GPa.
    young: f64,
    poisson: f64,
    compressive: Option<f64>,
    /// Mean over the span of its maker, 1e-6/K.
    expansion: f64,
    conductivity: f64,
    heat_capacity: f64,
    /// MPa·√m.
    toughness: Option<f64>,
}

const CERAMICS: &[Ceramic] = &[
    Ceramic {
        name: "Alumina 99.5 %",
        about: "Al2O3, sintered; the usual technical ceramic",
        color: [244, 242, 232],
        density: 3900.0,
        young: 370.0,
        poisson: 0.23,
        compressive: Some(2350.0),
        expansion: 7.2,
        conductivity: 32.0,
        heat_capacity: 780.0,
        toughness: Some(4.0),
    },
    Ceramic {
        name: "Zirconia Y-TZP",
        about: "ZrO2 with 3 mol % yttria, sintered; tough, insulates heat",
        color: [246, 246, 244],
        density: 6000.0,
        young: 200.0,
        poisson: 0.31,
        compressive: None,
        expansion: 10.5,
        conductivity: 3.0,
        heat_capacity: 460.0,
        toughness: None,
    },
    Ceramic {
        name: "Silicon nitride",
        about: "Si3N4, for bearings and shock by heat; grade SN240",
        color: [84, 86, 90],
        density: 3300.0,
        young: 300.0,
        poisson: 0.28,
        compressive: Some(3551.0),
        expansion: 2.8,
        conductivity: 27.0,
        heat_capacity: 650.0,
        toughness: Some(7.0),
    },
    Ceramic {
        name: "Silicon carbide",
        about: "SiC sintered without pressure and without free silicon, for seals and heat; grade SC1000",
        color: [66, 68, 72],
        density: 3160.0,
        young: 440.0,
        poisson: 0.17,
        compressive: Some(4200.0),
        expansion: 3.7,
        conductivity: 200.0,
        heat_capacity: 670.0,
        toughness: None,
    },
    Ceramic {
        name: "Silicon carbide, reaction bonded",
        about: "SiSiC with 20 % of free silicon: keeps its size in the furnace, for large parts; not above the 1410 \u{b0}C at which silicon melts; grade SSC-802",
        color: [72, 74, 80],
        density: 3000.0,
        young: 380.0,
        poisson: 0.18,
        compressive: None,
        expansion: 2.9,
        conductivity: 180.0,
        heat_capacity: 670.0,
        toughness: Some(4.0),
    },
    Ceramic {
        name: "Aluminium nitride",
        about: "AlN, conducts heat and insulates current; grade AN216A",
        color: [206, 204, 198],
        density: 3400.0,
        young: 320.0,
        poisson: 0.24,
        compressive: Some(3200.0),
        expansion: 4.6,
        conductivity: 150.0,
        heat_capacity: 710.0,
        toughness: Some(3.2),
    },
];

fn ceramic(c: &Ceramic) -> Material {
    let (source, span) = match c.name {
        "Silicon carbide, reaction bonded" => (COHERENT, "25 to 100"),
        _ => (KYOCERA, "40 to 400"),
    };
    let mut g = other("Ceramics", c.name, c.color)
        .about(c.about)
        .from(source)
        .density(c.density)
        .young(c.young * 1000.0)
        .poisson(c.poisson)
        .expansion(c.expansion)
        .note(&format!("Mean from {span} \u{b0}C"))
        .heat_capacity(c.heat_capacity);
    // Of silicon carbide the maker gives the fall with heat.
    g = match c.name {
        "Silicon carbide" => g.conductivity([(20.0, 200.0), (400.0, 100.0), (800.0, 71.0)]),
        _ => g.conductivity(c.conductivity),
    };
    if let Some(v) = c.compressive {
        g = g.compressive(v);
    }
    if let Some(v) = c.toughness {
        g = g.put(Slot::FractureToughness, v);
    }
    g.done()
}

/// A concrete class: name, compressive strength of the cylinder, secant
/// modulus and mean axial tensile strength, MPa.
const CONCRETES: [(&str, f64, f64, f64); 4] = [
    ("Concrete C20/25", 20.0, 30_000.0, 2.2),
    ("Concrete C25/30", 25.0, 31_000.0, 2.6),
    ("Concrete C30/37", 30.0, 33_000.0, 2.9),
    ("Concrete C40/50", 40.0, 35_000.0, 3.5),
];

fn concrete(&(name, compressive, young, tensile): &(&str, f64, f64, f64)) -> Material {
    other("Concrete", name, [170, 170, 164])
        .about("Uncracked and unreinforced")
        .density(2400.0)
        .conductivity(1.6)
        .heat_capacity(900.0)
        .stated(CONCRETE)
        .expansion(10.0)
        .young(young)
        .note("Secant modulus")
        .poisson(0.2)
        .note("Uncracked")
        .tensile(tensile)
        .note("Mean axial tensile strength")
        .compressive(compressive)
        .note("Smallest value: characteristic strength of the cylinder at 28 days, which 95 % of them reach")
        .done()
}
