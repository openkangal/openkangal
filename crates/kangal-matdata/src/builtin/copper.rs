// SPDX-License-Identifier: AGPL-3.0-or-later
//! Copper, brass, bronze and zinc of the built-in library
//! (docs/design/material-data.md).

use super::grade::{grade, Grade};
use crate::material::{Family, Material};
use crate::slot::Slot;

const DKI_COPPER: &str = "Deutsches Kupferinstitut, data sheet of Cu-ETP, tables";
const CDA: &str = "Copper Development Association, fact sheet, table of properties of copper";
const DKI_BRASS: &str = "Deutsches Kupferinstitut, data sheet of CuZn37, tables";
const WIELAND_BRASS: &str = "Wieland, data sheet of CuZn39Pb3";
const WIELAND_BRONZE: &str = "Wieland, data sheet of CuSn8";
const ZINC: &str = "International Zinc Association, table of the zinc die casting alloys";
const RADIATION: &str = "NASA RP-1121 (1984), table of metals";

pub(super) fn materials() -> Vec<Material> {
    vec![
        copper(),
        cuzn37(),
        cuzn39pb3(),
        cusn8(),
        zinc(ZP3),
        zinc(ZP5),
        zinc(ZP8),
    ]
}

fn alloy(name: &str, color: [u8; 3]) -> Grade {
    grade(Family::Metal, "Copper alloys", name, color)
}

fn copper() -> Material {
    alloy("Copper Cu-ETP", [190, 112, 72])
        .about("Soft; cold work raises the strength several times")
        .also("CW004A, C11000, 2.0065, E-Cu58")
        .from(DKI_COPPER)
        .density(8930.0)
        .young(110_000.0)
        .note("Annealed; cold worked 130 GPa at 20 \u{b0}C and 116 GPa at 300 \u{b0}C")
        .usual_poisson(0.34)
        .conductivity([
            (-100.0, 435.0),
            (20.0, 394.0),
            (100.0, 385.0),
            (200.0, 381.0),
            (300.0, 377.0),
        ])
        .heat_capacity([
            (20.0, 386.0),
            (100.0, 393.0),
            (200.0, 403.0),
            (300.0, 415.0),
        ])
        .unchecked()
        .expansion(17.0)
        .usual(70.0, 220.0, "soft")
        .from(DKI_COPPER)
        .put(Slot::MeltingTemperature, 1083.0)
        .put(Slot::MeltingEnd, 1083.0)
        .put(
            Slot::Resistivity,
            [
                (-200.0, 0.002),
                (-100.0, 0.009),
                (20.0, 0.018),
                (100.0, 0.023),
                (200.0, 0.03),
                (300.0, 0.042),
            ],
        )
        .from(CDA)
        .put(Slot::LatentHeat, 205_000.0)
        .from(RADIATION)
        .put(Slot::Emissivity, 0.04)
        .note("Sanded or tarnished foil; plain 0.02, black oxide 0.63")
        .done()
}

fn cuzn37() -> Material {
    alloy("Brass CuZn37", [205, 170, 90])
        .about(
            "Sheet and strip for drawing, half hard (R350); the strength depends on the cold work",
        )
        .also("CW508L, C27200, 2.0321, Ms63")
        .from(DKI_BRASS)
        .density(8440.0)
        .young([
            (20.0, 110_000.0),
            (100.0, 106_000.0),
            (200.0, 102_000.0),
            (300.0, 97_000.0),
            (400.0, 89_000.0),
            (500.0, 79_000.0),
        ])
        .usual_poisson(0.34)
        .expansion([(20.0, 19.0), (150.0, 19.0), (300.0, 21.0), (650.0, 23.0)])
        .conductivity([(-200.0, 50.0), (20.0, 120.0), (200.0, 142.0)])
        .heat_capacity(377.0)
        .least(
            170.0,
            350.0,
            "half hard, R350; soft R300 yields at 180 at most, hard R410 at 300",
        )
        .put(Slot::MeltingTemperature, 902.0)
        .put(Slot::MeltingEnd, 920.0)
        .put(Slot::Resistivity, [(20.0, 0.066), (200.0, 0.083)])
        .done()
}

fn cuzn39pb3() -> Material {
    alloy("Brass CuZn39Pb3", [212, 178, 98])
        .about("Free cutting brass, drawn bars (R430); the strength depends on the cold work")
        .also("CW614N, C38500, 2.0401, Ms58")
        .from(WIELAND_BRASS)
        .density(8460.0)
        .young(96_000.0)
        .usual_poisson(0.34)
        .expansion(21.4)
        .note("Mean up to 300 \u{b0}C")
        .conductivity(113.0)
        .least(220.0, 430.0, "drawn, R430")
        .put(Slot::MeltingTemperature, 880.0)
        .put(Slot::MeltingEnd, 895.0)
        .put(Slot::Resistivity, 0.0685)
        .note("From 14.6 MS/m")
        .put(Slot::Machinability, 100.0)
        .note("The reference of the copper alloys")
        .unchecked()
        .heat_capacity(377.0)
        .done()
}

fn cusn8() -> Material {
    alloy("Bronze CuSn8", [186, 134, 84])
        .about("Tin bronze for springs and bearings, medium hard; the strength depends on the cold work")
        .also("CW453K, C52100, 2.1030")
        .from(WIELAND_BRONZE)
        .density(8800.0)
        .young(115_000.0)
        .usual_poisson(0.34)
        .expansion(18.5)
        .note("Mean up to 300 \u{b0}C")
        .conductivity(58.0)
        .put(Slot::MeltingTemperature, 960.0)
        .put(Slot::MeltingEnd, 1020.0)
        .put(Slot::Resistivity, 0.154)
        .note("From 6.5 MS/m")
        .put(Slot::Machinability, 25.0)
        .note("Of free cutting brass")
        .unchecked()
        .heat_capacity(377.0)
        .usual(300.0, 450.0, "medium hard")
        .done()
}

struct Zinc {
    name: &'static str,
    also: &'static str,
    density: f64,
    young: f64,
    expansion: f64,
    conductivity: f64,
    heat_capacity: f64,
    strength: [f64; 2],
    brinell: f64,
    /// How the strength changes with wall and age.
    thicker: &'static str,
    melts: f64,
}

const WALL: &str = "Thick walls and age lower it";

const ZP3: Zinc = Zinc {
    name: "Zinc ZnAl4, die cast",
    also: "ZP0400, ZP3, Zamak 3",
    density: 6600.0,
    young: 84_300.0,
    expansion: 27.0,
    conductivity: 113.0,
    heat_capacity: 418.7,
    strength: [276.0, 315.0],
    brinell: 97.0,
    thicker: WALL,
    melts: 381.0,
};
const ZP5: Zinc = Zinc {
    name: "Zinc ZnAl4Cu1, die cast",
    also: "ZP0410, ZP5, Zamak 5",
    density: 6760.0,
    young: 84_500.0,
    expansion: 27.2,
    conductivity: 108.9,
    heat_capacity: 418.7,
    strength: [295.0, 331.0],
    brinell: 114.0,
    thicker: "Yields at 327 to 342 in walls of 0.75 mm and at 272 to 280 in 3 mm; after 10 days at 95 \u{b0}C at 241. Other tables give 228",
    melts: 380.0,
};
const ZP8: Zinc = Zinc {
    name: "Zinc ZnAl8Cu1, die cast",
    also: "ZP0810, ZP8, ZA-8",
    density: 6300.0,
    young: 82_700.0,
    expansion: 27.3,
    conductivity: 114.7,
    heat_capacity: 435.4,
    strength: [319.0, 387.0],
    brinell: 0.0,
    thicker: WALL,
    melts: 375.0,
};

fn zinc(z: Zinc) -> Material {
    let g = grade(Family::Metal, "Zinc alloys", z.name, [172, 178, 186])
        .about("Pressure die casting; creeps at room temperature and loses strength with age")
        .also(z.also)
        .from(ZINC)
        .density(z.density)
        .young(z.young)
        .usual_poisson(0.27)
        .expansion(z.expansion)
        .conductivity(z.conductivity)
        .heat_capacity(z.heat_capacity)
        .usual(
            z.strength[0],
            z.strength[1],
            &format!(
                "0.2 % offset, flat bar of 1.5 mm as cast, 8 weeks old, pulled at 10 mm/min. {}",
                z.thicker
            ),
        )
        .put(Slot::MeltingTemperature, z.melts);
    match z.brinell > 0.0 {
        true => g.put(Slot::HardnessBrinell, z.brinell),
        false => g,
    }
    .done()
}
