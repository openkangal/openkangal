// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steels for machine parts, springs, bearings and sheet of the built-in
//! library (docs/design/material-data.md).

use super::grade::{grade, Grade};
use crate::material::{Family, Material};
use crate::slot::Slot;

const GROUP: &str = "Machine steels";
const SPRINGS: &str = "Springs and bearings";
/// The physical values of the technical cards for steels with chromium and
/// molybdenum are those of DIN SEW 310.
const SEW: &str = "Lucefin Group, technical card of the grade, physical values after DIN SEW 310";
const QT: &str = "quenched and tempered, sections over 16 up to 40 mm";
const CARD: &str = "Lucefin Group, technical card of the grade";
const OVAKO: &str = "Ovako, data sheet of 16MnCr5";
const TESTS_52100: &str = "Fitted to the tests of NASA TN D-1574 (1963), table III, AISI 52100";

pub(super) fn materials() -> Vec<Material> {
    vec![
        c15(),
        c30(),
        c45(),
        sew(
            "Steel 34CrMo4",
            [148, 152, 160],
            7810.0,
            &[39.6, 41.6, 41.8, 40.3, 38.2, 36.0, 33.6],
        )
        .about("Alloy steel, quenched and tempered, sections over 16 up to 40 mm")
        .also("1.7220, AISI 4135, SCM435")
        .from(CARD)
        .least(650.0, 900.0, QT)
        .put(
            Slot::Resistivity,
            [(20.0, 0.263), (100.0, 0.308), (200.0, 0.378)],
        )
        .cyclic(1198.0, 0.12)
        .done(),
        sew(
            "Steel 42CrMo4",
            [146, 150, 158],
            7850.0,
            &[45.1, 45.1, 44.1, 41.9, 39.4, 36.9, 34.4],
        )
        .about("Alloy steel, quenched and tempered, sections over 16 up to 40 mm")
        .also("1.7225, AISI 4140, SCM440, 708M40")
        .from(CARD)
        .least(750.0, 1000.0, QT)
        .put(
            Slot::Resistivity,
            [(20.0, 0.231), (100.0, 0.284), (200.0, 0.358)],
        )
        .cyclic(1367.0, 0.10)
        .done(),
        sew(
            "Steel 30CrNiMo8",
            [142, 146, 154],
            7850.0,
            &[33.7, 36.2, 37.8, 37.2, 35.7, 34.0, 32.0],
        )
        .about("Alloy steel for large sections, quenched and tempered, over 16 up to 40 mm")
        .also("1.6580, 823M30")
        .from(CARD)
        .least(850.0, 1030.0, QT)
        .put(
            Slot::Resistivity,
            [(20.0, 0.309), (100.0, 0.354), (200.0, 0.418)],
        )
        .done(),
        crnimo6(),
        case_16mncr5(),
        case_18crnimo7(),
        free_cutting(),
        spring(),
        bearing(),
        dc01(),
    ]
}

fn steel(group: &str, name: &str, color: [u8; 3]) -> Grade {
    grade(Family::Metal, group, name, color)
}

/// A mean coefficient of expansion from 20 °C at 100, 200, ... °C; the first
/// also holds down to 20 °C.
fn hundreds(values: &[f64]) -> Vec<(f64, f64)> {
    let first = values.first().map(|v| (20.0, *v));
    let rest = (1..)
        .map(|i| 100.0 * f64::from(i))
        .zip(values.iter().copied());
    first.into_iter().chain(rest).collect()
}

/// Where the modulus over temperature of C45 and 34CrNiMo6 comes from.
const FALL: &str = "210 GPa of the Swiss Steel data sheet at 20 \u{b0}C, falling as in the table of DIN SEW 310 for low alloy steels";
const CARD_YOUNG: &str = "The Lucefin card gives 220 GPa at 20, 205 at 100 and 175 at 400 \u{b0}C";

/// The modulus of DIN SEW 310 brought to 210 GPa at 20 °C.
fn softened() -> [(f64, f64); 7] {
    SEW_YOUNG.map(|(t, v)| (t, (v / SEW_YOUNG[0].1 * 210.0).round() * 1000.0))
}

/// GPa over °C.
const SEW_YOUNG: [(f64, f64); 7] = [
    (20.0, 212.0),
    (100.0, 207.0),
    (200.0, 199.0),
    (300.0, 192.0),
    (400.0, 184.0),
    (500.0, 175.0),
    (600.0, 164.0),
];

/// The mean expansion the cards give for unalloyed steels.
const PLAIN: [f64; 6] = [11.1, 12.1, 12.9, 13.5, 13.9, 14.1];

/// A steel with the common values of DIN SEW 310, and its conductivity at 20
/// and at 100 to 600 °C.
fn sew(name: &str, color: [u8; 3], density: f64, conductivity: &[f64]) -> Grade {
    const AT: [f64; 7] = [20.0, 100.0, 200.0, 300.0, 400.0, 500.0, 600.0];
    let over = |v: &[f64]| -> Vec<(f64, f64)> { AT.into_iter().zip(v.iter().copied()).collect() };
    steel(GROUP, name, color)
        .from(SEW)
        .density(density)
        .young(SEW_YOUNG.map(|(t, v)| (t, v * 1000.0)))
        .note("Other data sheets of the grade give 210 GPa at 20 \u{b0}C")
        .usual_poisson(0.3)
        .expansion(&over(&[11.5, 12.1, 12.7, 13.2, 13.6, 14.0, 14.4])[..])
        .conductivity(&over(conductivity)[..])
        .heat_capacity(&over(&[461.0, 479.0, 499.0, 517.0, 536.0, 558.0, 587.0])[..])
}

fn c15() -> Material {
    steel(GROUP, "Steel C15", [156, 161, 168])
        .about("Case hardening steel without alloy, normalised; the core stays soft")
        .also("C15E, 1.1141, AISI 1015, S15C")
        .from(CARD)
        .density(7850.0)
        .young(210_000.0)
        .usual_poisson(0.3)
        .expansion(&hundreds(&PLAIN)[..])
        .conductivity([(20.0, 58.0), (100.0, 51.0), (200.0, 48.9)])
        .heat_capacity([
            (20.0, 460.0),
            (100.0, 486.0),
            (200.0, 519.0),
            (400.0, 599.0),
        ])
        .put(Slot::Resistivity, 0.11)
        .note("At 20 \u{b0}C")
        .least(
            295.0,
            540.0,
            "core after hardening, in blanks of 30 mm; for reference",
        )
        .strain_life([984.0, -0.13], [0.81, -0.58])
        .note("Normalised")
        .done()
}

fn c30() -> Material {
    steel(GROUP, "Steel C30", [153, 158, 166])
        .about("Carbon steel, normalised, sections over 16 up to 100 mm")
        .also("C30E, 1.1178, AISI 1030, S30C")
        .from(CARD)
        .density(7850.0)
        .young(210_000.0)
        .usual_poisson(0.3)
        .expansion(&hundreds(&PLAIN)[..])
        .conductivity(51.0)
        .note("At 100 \u{b0}C")
        .heat_capacity([(100.0, 486.0), (200.0, 519.0), (400.0, 599.0)])
        .put(Slot::Resistivity, 0.166)
        .note("At 20 \u{b0}C")
        .least(250.0, 480.0, "normalised, over 16 up to 100 mm")
        .done()
}

fn c45() -> Material {
    steel(GROUP, "Steel C45", [150, 155, 163])
        .about("Carbon steel, quenched and tempered, sections over 40 up to 100 mm; the strength depends on the treatment and the section")
        .also("C45E, 1.0503, 1.1191, AISI 1045, S45C, 080M46")
        .from(CARD)
        .density(7850.0)
        .estimated(FALL)
        .young(softened())
        .note(CARD_YOUNG)
        .usual_poisson(0.3)
        .from(CARD)
        .expansion(&hundreds(&PLAIN)[..])
        .conductivity([(20.0, 50.0), (100.0, 50.8)])
        .heat_capacity([(20.0, 460.0), (100.0, 486.0), (200.0, 519.0), (400.0, 586.0)])
        .put(Slot::Resistivity, [(20.0, 0.12), (100.0, 0.16), (200.0, 0.22)])
        .least(370.0, 630.0, "quenched and tempered, over 40 up to 100 mm; normalised 305 and 580 over 16 up to 100 mm")
        .strain_life([1405.0, -0.11], [0.61, -0.55])
        .note("Quenched and tempered to about 740 MPa")
        .cyclic(1078.0, 0.13)
        .note("Quenched and tempered to about 740 MPa")
        .done()
}

fn crnimo6() -> Material {
    steel(GROUP, "Steel 34CrNiMo6", [140, 144, 152])
        .about("Alloy steel for shafts and highly loaded parts, quenched and tempered, over 16 up to 40 mm; AISI 4340 is close to it but not the same")
        .also("1.6582, 817M40")
        .from(CARD)
        .density(7850.0)
        .estimated(FALL)
        .young(softened())
        .note(CARD_YOUNG)
        .usual_poisson(0.3)
        .from(CARD)
        .expansion(&hundreds(&PLAIN)[..])
        .conductivity(38.0)
        .heat_capacity(460.0)
        .put(Slot::Resistivity, 0.19)
        .note("At 20 \u{b0}C")
        .least(900.0, 1100.0, QT)
        .done()
}

fn case_16mncr5() -> Material {
    steel(GROUP, "Steel 16MnCr5", [152, 157, 165])
        .about("Case hardening steel; strength of the core after hardening, falls with the section")
        .also("1.7131")
        .from(OVAKO)
        .density(7800.0)
        .young(210_000.0)
        .poisson(0.3)
        .expansion(12.0)
        .note("Mean from 20 to 300 \u{b0}C")
        .conductivity(42.0)
        .note("Given as 40 to 45")
        .heat_capacity([(50.0, 460.0), (100.0, 480.0)])
        .unchecked()
        .yields(590.0)
        .note("Typical value of the core, not guaranteed")
        .from(CARD)
        .tensile(800.0)
        .note("Smallest value: core over 16 up to 40 mm; 1000 below 16 mm")
        .done()
}

fn case_18crnimo7() -> Material {
    steel(GROUP, "Steel 18CrNiMo7-6", [146, 151, 159])
        .about("Case hardening steel for gears; strength of the core, over 16 up to 40 mm")
        .also("1.6587")
        .from(CARD)
        .density(7850.0)
        .young(210_000.0)
        .usual_poisson(0.3)
        .expansion(&hundreds(&PLAIN[..5])[..])
        .conductivity(38.0)
        .heat_capacity(460.0)
        .put(Slot::Resistivity, 0.18)
        .note("At 20 \u{b0}C")
        .tensile(1100.0)
        .note("Smallest value: core over 16 up to 40 mm")
        .estimated("0.8 of the tensile strength, as bars tempered at 200 to 500 \u{b0}C have at least; to be checked")
        .yields(880.0)
        .note("Typical value, not guaranteed")
        .done()
}

fn free_cutting() -> Material {
    steel(GROUP, "Steel 11SMn30", [160, 164, 172])
        .about("Free cutting steel, cold drawn, over 16 up to 40 mm")
        .also("1.0715")
        .density(7850.0)
        .young(210_000.0)
        .poisson(0.3)
        .expansion(12.0)
        .conductivity(50.0)
        .heat_capacity(460.0)
        .from(CARD)
        .least(375.0, 460.0, "cold drawn, over 16 up to 40 mm")
        .done()
}

fn spring() -> Material {
    steel(SPRINGS, "Steel 51CrV4", [120, 124, 132])
        .about("Spring steel, quenched and tempered, sections over 16 up to 40 mm; a spring is treated to a higher strength")
        .also("1.8159, AISI 6150, SUP10")
        .from(CARD)
        .density(7850.0)
        .young(210_000.0)
        .usual_poisson(0.3)
        .expansion(&hundreds(&[12.2, 12.8, 13.3, 13.7, 14.2, 14.5, 14.7])[..])
        .conductivity(44.9)
        .least(800.0, 1000.0, QT)
        .unchecked()
        .heat_capacity(460.0)
        .done()
}

fn bearing() -> Material {
    steel(SPRINGS, "Steel 100Cr6", [136, 140, 150])
        .about(
            "Bearing steel, hardened and tempered at a low temperature; hard and notch sensitive",
        )
        .also("1.3505, AISI 52100, SUJ2")
        .from(CARD)
        .density(7810.0)
        .young(210_000.0)
        .usual_poisson(0.3)
        .expansion([(20.0, 11.4), (100.0, 11.4), (700.0, 14.7)])
        .conductivity(46.6)
        .heat_capacity(475.0)
        .put(Slot::Resistivity, 0.22)
        .note("At 20 \u{b0}C")
        .cyclic(3403.0, 0.15)
        .unchecked()
        .usual(1700.0, 2000.0, "hardened to about 60 HRC")
        .from(TESTS_52100)
        .strain_life([2546.0, -0.0859], [0.118, -0.5])
        .note("Hardened to a tensile strength of 2010 MPa; tests from 2 to 799 000 cycles")
        .unchecked()
        .put(Slot::HardnessRockwellC, 60.0)
        .done()
}

fn dc01() -> Material {
    steel("Sheet steels", "Steel DC01", [166, 171, 178])
        .about("Cold rolled sheet for forming; forming raises the yield strength")
        .also("1.0330, formerly St 12")
        .density(7850.0)
        .young(210_000.0)
        .poisson(0.3)
        .expansion(12.0)
        .conductivity(55.0)
        .heat_capacity(460.0)
        .usual(200.0, 330.0, "")
        .done()
}
