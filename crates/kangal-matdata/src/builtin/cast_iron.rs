// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cast irons of the built-in library (docs/design/material-data.md).

use super::grade::{grade, Grade};
use crate::material::{Family, Material};
use crate::slot::Slot;
use crate::unit::Unit;
use crate::value::{Quality, Value};

const GREY: &str = "Kemptener Eisengiesserei, works standard after EN 1561, table";
const DUCTILE: &str = "Kemptener Eisengiesserei, works standard after EN 1563, table";

pub(super) fn materials() -> Vec<Material> {
    DUCTILES
        .iter()
        .map(gjs)
        .chain(GREYS.iter().map(gjl))
        .collect()
}

fn iron(name: &str, color: [u8; 3]) -> Grade {
    grade(Family::Metal, "Cast iron", name, color)
}

/// Ductile iron, separately cast bars.
struct Ductile {
    name: &'static str,
    about: &'static str,
    also: &'static str,
    color: [u8; 3],
    density: f64,
    young: f64,
    /// At 330 °C.
    conductivity: f64,
    /// Ω·mm²/m.
    resistivity: f64,
    /// Smallest 0.2 % proof stress and tensile strength, MPa.
    strength: [f64; 2],
    /// Endured by a bar without a notch, MPa.
    endurance: f64,
    /// MPa·√m.
    toughness: f64,
}

const DUCTILES: &[Ductile] = &[
    Ductile {
        name: "Cast iron EN-GJS-350-22-LT",
        about: "Ductile iron, ferritic, tested for impact at -40 \u{b0}C",
        also: "EN-JS1015, GGG-35.3",
        color: [107, 110, 114],
        density: 7100.0,
        young: 169_000.0,
        conductivity: 36.2,
        resistivity: 0.5,
        strength: [220.0, 350.0],
        endurance: 180.0,
        toughness: 90.0,
    },
    Ductile {
        name: "Cast iron EN-GJS-400",
        about: "Ductile iron, ferritic",
        also: "EN-GJS-400-15, EN-JS1030, 0.7040, GGG-40",
        color: [105, 108, 112],
        density: 7100.0,
        young: 169_000.0,
        conductivity: 36.2,
        resistivity: 0.5,
        strength: [250.0, 400.0],
        endurance: 200.0,
        toughness: 82.0,
    },
    Ductile {
        name: "Cast iron EN-GJS-500-7",
        about: "Ductile iron, partly pearlitic",
        also: "EN-JS1050, 0.7050, GGG-50",
        color: [100, 103, 107],
        density: 7100.0,
        young: 169_000.0,
        conductivity: 35.2,
        resistivity: 0.51,
        strength: [320.0, 500.0],
        endurance: 224.0,
        toughness: 63.0,
    },
    Ductile {
        name: "Cast iron EN-GJS-600-3",
        about: "Ductile iron, mostly pearlitic",
        also: "EN-JS1060, 0.7060, GGG-60",
        color: [97, 100, 104],
        density: 7200.0,
        young: 174_000.0,
        conductivity: 35.2,
        resistivity: 0.53,
        strength: [370.0, 600.0],
        endurance: 248.0,
        toughness: 38.0,
    },
    Ductile {
        name: "Cast iron EN-GJS-700-2",
        about: "Ductile iron, pearlitic, for crankshafts and gears",
        also: "EN-JS1070, 0.7070, GGG-70",
        color: [94, 97, 101],
        density: 7200.0,
        young: 176_000.0,
        conductivity: 31.1,
        resistivity: 0.54,
        strength: [420.0, 700.0],
        endurance: 280.0,
        toughness: 30.0,
    },
];

fn gjs(d: &Ductile) -> Material {
    let [yields, tensile] = d.strength;
    iron(d.name, d.color)
        .about(&format!(
            "{}. Endures about {} MPa in alternating load, bar without a notch",
            d.about, d.endurance
        ))
        .also(d.also)
        .from(DUCTILE)
        .density(d.density)
        .young(d.young)
        .usual_poisson(0.275)
        .expansion(12.5)
        .note("Mean from 20 to 400 \u{b0}C")
        .conductivity(d.conductivity)
        .note("At 330 \u{b0}C")
        .heat_capacity(515.0)
        .note("Mean from 20 to 550 \u{b0}C")
        .put(Slot::Resistivity, d.resistivity)
        .put(Slot::FractureToughness, d.toughness)
        .least(
            yields,
            tensile,
            "separately cast bar up to 30 mm; in thick walls less",
        )
        .done()
}

struct Grey {
    name: &'static str,
    also: &'static str,
    color: [u8; 3],
    density: f64,
    /// GPa, from high to low load.
    young: [f64; 2],
    /// At 100 and 500 °C.
    conductivity: [f64; 2],
    /// Ω·mm²/m.
    resistivity: f64,
    tensile: f64,
    compressive: f64,
    /// Alternating bending and tension, MPa.
    endurance: [f64; 2],
    /// MPa·√mm.
    toughness: f64,
}

const GREYS: [Grey; 4] = [
    Grey {
        name: "Cast iron EN-GJL-150",
        also: "EN-JL1020, 0.6015, GG-15",
        color: [104, 106, 109],
        density: 7100.0,
        young: [78.0, 103.0],
        conductivity: [52.5, 48.5],
        resistivity: 0.80,
        tensile: 150.0,
        compressive: 600.0,
        endurance: [70.0, 40.0],
        toughness: 320.0,
    },
    Grey {
        name: "Cast iron EN-GJL-200",
        also: "EN-JL1030, 0.6020, GG-20",
        color: [100, 102, 106],
        density: 7150.0,
        young: [88.0, 113.0],
        conductivity: [50.0, 46.0],
        resistivity: 0.77,
        tensile: 200.0,
        compressive: 720.0,
        endurance: [90.0, 50.0],
        toughness: 400.0,
    },
    Grey {
        name: "Cast iron EN-GJL-250",
        also: "EN-JL1040, 0.6025, GG-25",
        color: [95, 98, 102],
        density: 7200.0,
        young: [103.0, 118.0],
        conductivity: [48.5, 44.5],
        resistivity: 0.73,
        tensile: 250.0,
        compressive: 840.0,
        endurance: [120.0, 60.0],
        toughness: 480.0,
    },
    Grey {
        name: "Cast iron EN-GJL-300",
        also: "EN-JL1050, 0.6030, GG-30",
        color: [91, 94, 98],
        density: 7250.0,
        young: [108.0, 137.0],
        conductivity: [47.5, 43.0],
        resistivity: 0.70,
        tensile: 300.0,
        compressive: 960.0,
        endurance: [140.0, 75.0],
        toughness: 560.0,
    },
];

fn gjl(g: &Grey) -> Material {
    let [bending, tension] = g.endurance;
    let [low, high] = g.young;
    iron(g.name, g.color)
        .about(&format!(
            "Grey iron: brittle, without a yield point, several times stronger in compression. Endures {bending} MPa in alternating bending, {tension} MPa in alternating tension"
        ))
        .also(g.also)
        .from(GREY)
        .density(g.density)
        .young((low + high) * 500.0)
        .note(&format!("Middle of {low} to {high} GPa: it falls with the load"))
        .poisson(0.26)
        .expansion([(20.0, 11.7), (200.0, 11.7), (400.0, 13.0)])
        .conductivity([(100.0, g.conductivity[0]), (500.0, g.conductivity[1])])
        .heat_capacity([(20.0, 460.0), (200.0, 460.0), (600.0, 535.0)])
        .note("Mean values from 20 \u{b0}C")
        .put(Slot::Resistivity, g.resistivity)
        .tensile(g.tensile)
        .note("Smallest value: separately cast bar of 30 mm; in thick walls less")
        .compressive(g.compressive)
        .with(|m| {
            let v = Value::constant(g.toughness, Unit::MPaSqrtMm).sourced(Quality::Typical, GREY);
            m.fracture_toughness = Some(v);
        })
        .done()
}
