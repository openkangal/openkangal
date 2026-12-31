// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wrought aluminium alloys of the built-in library
//! (docs/design/material-data.md).

use super::curves;
use super::grade::{grade, Grade};
use crate::material::{Family, Material};
use crate::slot::Slot;

const BIKAR: &str = "BIKAR-Metalle, data sheets of the alloys, physical table";
const SHEET: &str = "BIKAR-Metalle, data sheets of the alloys, smallest values of EN 485-2 there";
const PROFILES: &str = "thyssenkrupp, data sheet of EN AW-6060 (2020), extruded profiles";
const HOT: &str = "J. Maljaars and others, TNO (2010), equation for the alloy series";
const H6061: &str = "NASA CR-123772 (1972), handbook of 6061, table of chapter 9";
const H7075: &str = "NASA handbook of 7075, NTRS 19720022809, table of chapter 9";
const FATIGUE_2014: &str =
    "Fitted to the tests of NASA TN D-1574 (1963), table III, 2014-T6 aluminium";
const RADIATION: &str = "NASA RP-1121 (1984), table of anodised aluminium";

const BENDS: &str = "Color Metal, table of the least bend radius of aluminium sheet";
/// Inside radius over the thickness of a bend by 90 degrees, and for which sheet.
const LEAST_BENDS: &[(&str, f64, &str)] = &[
    ("Aluminium 1050A-H14", 1.0, "Sheet up to 3 mm"),
    ("Aluminium 2017A-T451", 5.0, "Sheet up to 6 mm"),
    ("Aluminium 2024-T3", 4.0, "Sheet up to 3 mm; 5 up to 6 mm"),
    (
        "Aluminium 5083-H111",
        1.0,
        "Sheet up to 3 mm; 1.5 up to 6 mm",
    ),
    ("Aluminium 5754-H111", 1.0, "Sheet up to 6 mm"),
    (
        "Aluminium 6082-T6",
        2.5,
        "Sheet up to 1.5 mm; 3.5 up to 3 mm",
    ),
];

/// The physical values of the sheet for one alloy.
struct Alloy {
    name: &'static str,
    about: &'static str,
    also: &'static str,
    /// g/cm³.
    density: f64,
    /// GPa.
    young: f64,
    /// Mean from 20 °C to 100, 200, 300 °C, 1e-6/K; as many as are given.
    expansion: &'static [f64],
    /// The span given, W/(m·K).
    conductivity: [f64; 2],
    /// The span of the electrical conductivity given, MS/m.
    siemens: [f64; 2],
    heat_capacity: Option<f64>,
    /// 0.2 % proof stress and tensile strength, MPa.
    strength: [f64; 2],
    /// What the strengths hold for.
    size: &'static str,
}

const ALLOYS: &[Alloy] = &[
    Alloy {
        name: "Aluminium 1050A-H14",
        about: "Pure aluminium, half hard sheet; best for deep drawing and reflectors",
        also: "EN AW-1050A, Al99.5, 3.0255",
        density: 2.70,
        young: 69.0,
        expansion: &[23.5, 24.4, 25.4],
        conductivity: [210.0, 220.0],
        siemens: [34.0, 36.0],
        heat_capacity: Some(900.0),
        strength: [85.0, 105.0],
        size: "Sheet up to 25 mm",
    },
    Alloy {
        name: "Aluminium 2007-T3",
        about: "Bars for turned parts with short chips; not for welding or anodising",
        also: "EN AW-2007, AlCu4PbMgMn, 3.1645",
        density: 2.85,
        young: 72.5,
        expansion: &[23.0],
        conductivity: [130.0, 160.0],
        siemens: [18.0, 22.0],
        heat_capacity: Some(860.0),
        strength: [240.0, 370.0],
        size: "Drawn bars",
    },
    Alloy {
        name: "Aluminium 2011-T3",
        about: "Bars for turned parts, the best to cut; resists corrosion badly",
        also: "EN AW-2011, AlCu6BiPb, 3.1655",
        density: 2.82,
        young: 72.5,
        expansion: &[23.4, 24.0, 25.0],
        conductivity: [170.0, 220.0],
        siemens: [24.0, 32.0],
        heat_capacity: Some(864.0),
        strength: [250.0, 300.0],
        size: "Drawn bars",
    },
    Alloy {
        name: "Aluminium 2017A-T451",
        about: "Strong plate for machined parts, little resistance to corrosion",
        also: "EN AW-2017A, AlCu4MgSi(A), 3.1325",
        density: 2.80,
        young: 72.5,
        expansion: &[23.0],
        conductivity: [130.0, 200.0],
        siemens: [18.0, 28.0],
        heat_capacity: None,
        strength: [250.0, 390.0],
        size: "Plate over 12.5 up to 40 mm",
    },
    Alloy {
        name: "Aluminium 2024-T3",
        about: "Wrought, high strength, little resistance to corrosion",
        also: "EN AW-2024, AlCu4Mg1, 3.1355",
        density: 2.77,
        young: 73.0,
        expansion: &[22.9, 23.8, 24.7],
        conductivity: [130.0, 150.0],
        siemens: [18.0, 21.0],
        heat_capacity: Some(875.0),
        strength: [290.0, 435.0],
        size: "Sheet",
    },
    Alloy {
        name: "Aluminium 5005A-H14",
        about: "Sheet for covers and fronts, anodises evenly",
        also: "EN AW-5005A, AlMg1(C)",
        density: 2.69,
        young: 69.5,
        expansion: &[23.6, 24.5, 25.5],
        conductivity: [160.0, 220.0],
        siemens: [23.0, 31.0],
        heat_capacity: None,
        strength: [110.0, 145.0],
        size: "Sheet",
    },
    Alloy {
        name: "Aluminium 5083-H111",
        about: "Sheet and plate, resists sea water, weldable",
        also: "EN AW-5083, AlMg4.5Mn0.7, 3.3547",
        density: 2.66,
        young: 71.0,
        expansion: &[24.2, 25.0, 26.0],
        conductivity: [110.0, 140.0],
        siemens: [16.0, 19.0],
        heat_capacity: Some(900.0),
        strength: [125.0, 275.0],
        size: "Sheet",
    },
    Alloy {
        name: "Aluminium 5754-H111",
        about: "Sheet for bent and welded parts, resists corrosion",
        also: "EN AW-5754, AlMg3, 3.3535",
        density: 2.67,
        young: 70.5,
        expansion: &[23.9],
        conductivity: [140.0, 160.0],
        siemens: [20.0, 23.0],
        heat_capacity: None,
        strength: [80.0, 190.0],
        size: "Sheet",
    },
    Alloy {
        name: "Aluminium 6060-T66",
        about: "Extruded profiles",
        also: "EN AW-6060, AlMgSi, 3.3206",
        density: 2.70,
        young: 69.5,
        expansion: &[23.4, 24.5, 25.6],
        conductivity: [200.0, 220.0],
        siemens: [34.0, 38.0],
        heat_capacity: Some(898.0),
        strength: [160.0, 215.0],
        size: "profiles with walls up to 5 mm; 150 and 195 up to 25 mm",
    },
    Alloy {
        name: "Aluminium 6082-T6",
        about: "Wrought, solution treated and aged; the usual alloy for machined parts in Europe",
        also: "EN AW-6082, AlSi1MgMn, 3.2315",
        density: 2.70,
        young: 70.0,
        expansion: &[23.4],
        conductivity: [170.0, 220.0],
        siemens: [24.0, 32.0],
        heat_capacity: Some(896.0),
        strength: [260.0, 310.0],
        size: "Sheet up to 6 mm; 255 and 300 up to 12.5 mm, 240 and 295 for thicker plate",
    },
    Alloy {
        name: "Aluminium 7020-T6",
        about: "Welded structures; regains strength beside the weld",
        also: "EN AW-7020, AlZn4.5Mg1, 3.4335",
        density: 2.77,
        young: 70.0,
        expansion: &[23.1, 24.0, 25.0],
        conductivity: [130.0, 160.0],
        siemens: [19.0, 23.0],
        heat_capacity: Some(875.0),
        strength: [280.0, 350.0],
        size: "Sheet and plate",
    },
    Alloy {
        name: "Aluminium 7022-T651",
        about: "High strength plate for tools and moulds, relieved of stress",
        also: "EN AW-7022, AlZn5Mg3Cu, 3.4345",
        density: 2.78,
        young: 70.0,
        expansion: &[23.6],
        conductivity: [130.0, 160.0],
        siemens: [18.0, 22.0],
        heat_capacity: None,
        strength: [370.0, 450.0],
        size: "Plate",
    },
];

pub(super) fn materials() -> Vec<Material> {
    let mut all: Vec<Material> = ALLOYS.iter().map(written).collect();
    let after = |name: &str| ALLOYS.iter().position(|a| a.name == name).unwrap_or(0) + 1;
    all.insert(after("Aluminium 6060-T66"), al_6061());
    all.insert(after("Aluminium 2011-T3"), al_2014());
    all.push(al_7075());
    all
}

fn wrought(name: &str, color: [u8; 3]) -> Grade {
    grade(Family::Metal, "Aluminium alloys", name, color)
}

/// The modulus of the 6xxx and 5xxx alloys falls as `-10 T - 0.21 T²` with T
/// in °C, MPa; here from the value at 20 °C.
fn softened(young: f64) -> Vec<(f64, f64)> {
    let fall = |t: f64| 10.0 * t + 0.21 * t * t;
    [20.0, 50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0]
        .map(|t| (t, (young - fall(t) + fall(20.0)).round()))
        .to_vec()
}

/// The emissivity of a surface as rolled or machined.
fn radiates(g: Grade) -> Grade {
    g.from(RADIATION).put(Slot::Emissivity, 0.04).note(
        "Plain metal; clear anodised 0.76 to 0.84, black anodised 0.82 to 0.86, painted about 0.9",
    )
}

fn written(a: &Alloy) -> Material {
    let color = match a.name.as_bytes().get(10) {
        Some(b'2' | b'7') => [188, 192, 200],
        Some(b'5') => [205, 208, 212],
        _ => [200, 204, 210],
    };
    let g = wrought(a.name, color)
        .about(a.about)
        .also(a.also)
        .from(BIKAR)
        .density(a.density * 1000.0);
    // Series 5 and 6 have a law for the fall with heat, the others not.
    let g = match a.name.as_bytes().get(10) {
        Some(b'5' | b'6') => (g.from(HOT).young(&softened(a.young * 1000.0)[..]))
            .note("The fall with heat; the value at 20 \u{b0}C is that of the BIKAR data sheet"),
        _ => g.young(a.young * 1000.0),
    };
    let g = g.usual_poisson(0.33).from(BIKAR);
    let g = match *a.expansion {
        [one] => g.expansion(one),
        ref all => {
            let hot = [100.0, 200.0, 300.0].into_iter().zip(all.iter().copied());
            let points: Vec<_> = [(20.0, all[0])].into_iter().chain(hot).collect();
            g.expansion(&points[..])
        }
    };
    let [low, high] = a.conductivity;
    let g = g.conductivity(0.5 * (low + high)).note(&format!(
        "Middle of the span {low} to {high}, which the temper decides"
    ));
    let [low, high] = a.siemens;
    // Ω·mm²/m; the span does not say more than four digits after the point.
    let resistivity = (2.0 / (low + high) * 1e4).round() / 1e4;
    let g = g.put(Slot::Resistivity, resistivity).note(&format!(
        "Middle of the span {low} to {high} MS/m, which the temper decides"
    ));
    let g = match a.heat_capacity {
        Some(c) => g.heat_capacity(c),
        None => g.unchecked().heat_capacity(890.0),
    };
    let g = match a.name {
        "Aluminium 6060-T66" => g.from(PROFILES),
        _ => g.from(SHEET),
    };
    let [yields, tensile] = a.strength;
    let g = g.least(yields, tensile, a.size);
    let bends = LEAST_BENDS.iter().find(|b| b.0 == a.name);
    let g = match bends {
        Some((_, ratio, size)) => g.from(BENDS).put(Slot::LeastBend, *ratio).note(size),
        None => g,
    };
    radiates(g).done()
}

fn al_6061() -> Material {
    let g = wrought("Aluminium 6061-T6", [196, 200, 206])
        .about("Wrought, solution treated and aged; common in America")
        .also("EN AW-6061, AlMg1SiCu, 3.3211, UNS A96061")
        .from(H6061)
        .density(2700.0)
        .from(HOT)
        .young(&softened(69_000.0)[..])
        .usual_poisson(0.33)
        .from(H6061)
        .expansion(23.4)
        .conductivity(167.0)
        .note("Temper T6; T4 155, annealed 180")
        .from(HOT)
        .heat_capacity([(20.0, 900.0), (500.0, 1100.0)])
        .from(SHEET)
        .least(
            240.0,
            290.0,
            "sheet and plate up to 80 mm; typical 276 and 310",
        )
        .with(|m| m.stress_strain = Some(curves::al_6061_t6()));
    radiates(g).done()
}

/// Its strain life is the best known of the copper alloys.
fn al_2014() -> Material {
    let g = wrought("Aluminium 2014-T6", [186, 190, 198])
        .about("Forgings of high strength, with a strain life from tests; little resistance to corrosion")
        .also("EN AW-2014, AlCu4SiMg, 3.1255, UNS A92014")
        .density(2800.0)
        .from("NASA TN D-1574 (1963), table II")
        .young(69_000.0)
        .poisson(0.33)
        .usual(462.0, 510.0, "measured mean of the bars tested")
        .from(FATIGUE_2014)
        .strain_life([762.0, -0.088], [0.512, -0.733])
        .note("13 tests from 4 to 418 000 cycles")
        .unchecked()
        .expansion(23.0)
        .conductivity(155.0)
        .heat_capacity(880.0);
    radiates(g).done()
}

fn al_7075() -> Material {
    // Read from figure 7.223, in % of room temperature.
    let young = [
        (20.0, 100.0),
        (93.0, 96.0),
        (149.0, 90.0),
        (204.0, 79.0),
        (260.0, 66.0),
        (316.0, 49.0),
    ];
    let g = wrought("Aluminium 7075-T6", [186, 191, 199])
        .about("Wrought, high strength; loses it above about 120 \u{b0}C")
        .also("EN AW-7075, AlZn5.5MgCu, 3.4365, UNS A97075")
        .from(H7075)
        .density(2800.0)
        .from("NASA handbook of 7075, NTRS 19720022809, table and figure 7.223")
        .young(young.map(|(t, share)| (t, 717.0 * share)))
        .note("The fall with heat was read from the figure")
        .usual_poisson(0.33)
        .from(BIKAR)
        .expansion([(20.0, 23.4), (100.0, 23.4), (200.0, 24.3), (300.0, 25.2)])
        .from(H7075)
        .conductivity(130.0)
        .put(Slot::Resistivity, 0.052)
        .note("Temper T6 at 20 \u{b0}C")
        .from("NASA handbook of 7075, NTRS 19720022809, chapter 3 and table")
        .put(Slot::MeltingTemperature, 477.0)
        .put(Slot::MeltingEnd, 638.0)
        .from("BIKAR-Metalle and the NASA handbook of 7075, tables")
        .heat_capacity([(20.0, 862.0), (100.0, 963.0)])
        .from(SHEET)
        .least(
            460.0,
            525.0,
            "sheet and plate up to 50 mm; typical 503 and 572 in the NASA handbook",
        )
        .with(|m| m.stress_strain = Some(curves::al_7075_t6()));
    radiates(g).done()
}
