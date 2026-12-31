// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool steels of the built-in library (docs/design/material-data.md).

use super::grade::{grade, Grade};
use crate::material::{Family, Material};
use crate::slot::Slot;

const SVERKER: &str = "Uddeholm, data sheet of Sverker 21";
const ORVAR: &str = "Uddeholm, data sheet of Orvar Supreme";
const S600: &str = "voestalpine B\u{f6}hler Edelstahl, data sheet of S600";
const K460: &str = "voestalpine B\u{f6}hler Edelstahl, data sheet of K460";
const CARD: &str = "Lucefin Group, technical card of the grade";

pub(super) fn materials() -> Vec<Material> {
    vec![o1(), d2(), h13(), p20(), m2()]
}

fn tool(name: &str, color: [u8; 3]) -> Grade {
    grade(Family::Metal, "Tool steels", name, color)
}

fn o1() -> Material {
    tool("Tool steel 100MnCrW4", [128, 132, 140])
        .about("Cold work steel hardened in oil, for gauges, punches and small series; no strength given, it depends on the hardness")
        .also("1.2510, AISI O1")
        .from(K460)
        .density(7850.0)
        .young(210_000.0)
        .usual_poisson(0.3)
        .expansion([
            (20.0, 11.5),
            (100.0, 11.5),
            (200.0, 12.0),
            (300.0, 12.2),
            (400.0, 12.5),
            (500.0, 12.8),
        ])
        .conductivity(30.0)
        .heat_capacity(460.0)
        .put(Slot::Resistivity, 0.35)
        .note("At 20 \u{b0}C")
        .done()
}

fn d2() -> Material {
    tool("Tool steel X153CrMoV12", [122, 126, 136])
        .about("Cold work steel with 12 % chromium for cutting dies, here at 62 HRC")
        .also("1.2379, AISI D2")
        .from(SVERKER)
        .density(7700.0)
        .young([(20.0, 210_000.0), (200.0, 200_000.0), (400.0, 180_000.0)])
        .usual_poisson(0.3)
        .expansion([(20.0, 11.2), (200.0, 11.2), (400.0, 12.0)])
        .note("Tempered at a high temperature")
        .conductivity([(20.0, 20.0), (200.0, 21.0), (400.0, 23.0)])
        .heat_capacity(460.0)
        .from("voestalpine B\u{f6}hler, data sheet of K110")
        .put(Slot::Resistivity, 0.65)
        .note("At 20 \u{b0}C")
        .from(SVERKER)
        .compressive(2200.0)
        .note("0.2 % proof stress in compression at 62 HRC; 2150 at 60, 1900 at 55, 1650 at 50 HRC")
        .put(Slot::HardnessRockwellC, 62.0)
        .done()
}

fn h13() -> Material {
    tool("Tool steel X40CrMoV5-1", [126, 130, 139])
        .about("Hot work steel for die casting and extrusion dies, here at 45 HRC")
        .also("1.2344, AISI H13, SKD61")
        .from(ORVAR)
        .density(7800.0)
        .young([(20.0, 210_000.0), (400.0, 180_000.0), (600.0, 140_000.0)])
        .usual_poisson(0.3)
        .expansion([(20.0, 12.6), (400.0, 12.6), (600.0, 13.2)])
        .conductivity([(20.0, 25.0), (400.0, 29.0), (600.0, 30.0)])
        .usual(1280.0, 1420.0, "at 45 HRC; 1520 and 1820 at 52 HRC")
        .put(Slot::HardnessRockwellC, 45.0)
        .unchecked()
        .heat_capacity(460.0)
        .done()
}

fn p20() -> Material {
    tool("Tool steel 40CrMnMo7", [138, 142, 150])
        .about("Steel for plastic moulds, delivered quenched and tempered at about 300 HB")
        .also("1.2311")
        .from(CARD)
        .density(7830.0)
        .young([(20.0, 210_000.0), (250.0, 196_000.0), (500.0, 177_000.0)])
        .usual_poisson(0.3)
        .expansion([
            (20.0, 12.8),
            (100.0, 12.8),
            (200.0, 13.0),
            (250.0, 13.4),
            (300.0, 13.8),
        ])
        .conductivity([(20.0, 34.0), (250.0, 33.4), (500.0, 33.0)])
        .heat_capacity(460.0)
        .put(Slot::Resistivity, 0.19)
        .note("At 20 \u{b0}C")
        .usual(
            880.0,
            1000.0,
            "mean of the outer 100 mm; less in the middle of thick blocks",
        )
        .done()
}

fn m2() -> Material {
    tool("High speed steel HS6-5-2C", [112, 116, 126])
        .about("High speed steel for drills, taps and cutters; no strength given, it depends on the hardness")
        .also("1.3343, AISI M2, SKH51")
        .from(S600)
        .density(8070.0)
        .young(219_000.0)
        .usual_poisson(0.3)
        .expansion([
            (20.0, 11.5),
            (100.0, 11.5),
            (200.0, 11.7),
            (300.0, 12.2),
            (400.0, 12.4),
            (500.0, 12.7),
            (600.0, 13.0),
            (700.0, 12.9),
        ])
        .conductivity(21.8)
        .heat_capacity(433.0)
        .put(Slot::Resistivity, 0.47)
        .note("At 20 \u{b0}C")
        .done()
}
