// SPDX-License-Identifier: AGPL-3.0-or-later
//! Woods of the built-in library, with directions: material x along the
//! grain, y radial, z tangential. The elastic values differ by a quarter from
//! tree to tree (docs/design/material-data.md).

use super::grade::grade;
use crate::material::{Family, Material};
use crate::slot::Slot;

const HANDBOOK: &str =
    "USDA Forest Products Laboratory, Wood Handbook, FPL-GTR-113 (1999), chapter 4";

const BEECH: &str = "Measured on European beech at 12.5 % moisture: P. Obara, Archives of Civil Engineering 64 (2018), table 2";
const SPRUCE: &str =
    "Measured on Norway spruce: P. Obara, Archives of Civil Engineering 64 (2018), table 1";

struct Wood {
    name: &'static str,
    about: &'static str,
    color: [u8; 3],
    /// At 12 % moisture, over the volume at 12 %: by the mass when dry.
    gravity: f64,
    /// From bending, MPa.
    young: f64,
    /// Tangential and radial over that along the grain.
    across: [f64; 2],
    /// GRT, GLT, GLR over the modulus along the grain; zero: not in the table.
    shear: [f64; 3],
    /// νRT, νLT, νLR.
    poisson: [f64; 3],
    /// Bending, compression along and across the grain, MPa.
    strength: [f64; 3],
    /// Shear along the grain, tension across it, MPa; zero: not in the table.
    weak: [f64; 2],
}

const WOODS: &[Wood] = &[
    Wood {
        name: "Red oak",
        about: "Northern red oak",
        color: [178, 130, 92],
        gravity: 0.63,
        young: 12_500.0,
        across: [0.082, 0.154],
        shear: [0.0, 0.081, 0.089],
        poisson: [0.56, 0.448, 0.35],
        strength: [99.0, 46.6, 7.0],
        weak: [12.3, 5.5],
    },
    Wood {
        name: "White ash",
        about: "White ash; tough, for handles",
        color: [214, 190, 152],
        gravity: 0.60,
        young: 12_000.0,
        across: [0.080, 0.125],
        shear: [0.0, 0.077, 0.109],
        poisson: [0.684, 0.44, 0.371],
        strength: [103.0, 51.1, 8.0],
        weak: [13.2, 6.5],
    },
    Wood {
        name: "Yellow birch",
        about: "Yellow birch; the usual birch of plywood is close to it",
        color: [220, 196, 158],
        gravity: 0.62,
        young: 13_900.0,
        across: [0.050, 0.078],
        shear: [0.017, 0.068, 0.074],
        poisson: [0.697, 0.451, 0.426],
        strength: [114.0, 56.3, 6.7],
        weak: [13.0, 6.3],
    },
    Wood {
        name: "Sugar maple",
        about: "Sugar maple; hard and even",
        color: [222, 198, 166],
        gravity: 0.63,
        young: 12_600.0,
        across: [0.065, 0.132],
        shear: [0.0, 0.063, 0.111],
        poisson: [0.774, 0.476, 0.424],
        strength: [109.0, 54.0, 10.1],
        weak: [16.1, 0.0],
    },
    Wood {
        name: "Douglas fir",
        about: "Coast Douglas fir; structural timber",
        color: [212, 168, 118],
        gravity: 0.48,
        young: 13_400.0,
        across: [0.050, 0.068],
        shear: [0.007, 0.078, 0.064],
        poisson: [0.39, 0.449, 0.292],
        strength: [85.0, 49.9, 5.5],
        weak: [7.8, 2.3],
    },
    Wood {
        name: "Southern pine",
        about: "Loblolly pine; structural timber",
        color: [224, 192, 138],
        gravity: 0.51,
        young: 12_300.0,
        across: [0.078, 0.113],
        shear: [0.013, 0.081, 0.082],
        poisson: [0.382, 0.292, 0.328],
        strength: [88.0, 49.2, 5.4],
        weak: [9.6, 3.2],
    },
];

/// The smallest ratio GRT / EL of the hardwoods in the table with a density
/// near these; it stands in where the table has none.
const ROLLING: f64 = 0.011;

/// Shear strength across the grain over that along it: 18 % to 28 % in tests.
const ROLLING_STRENGTH: f64 = 0.18;

const PRESSED_ACROSS: &str =
    "Where it starts to give way for good; the table does not tell radial and tangential apart";
const NOT_APART: &str = "The table does not tell radial and tangential apart";

/// Woods of Europe; the elastic constants of two were measured, the rest are
/// examples.
struct Local {
    name: &'static str,
    color: [u8; 3],
    /// kg/m³.
    density: f64,
    /// Along the grain, radial, tangential, MPa.
    young: [f64; 3],
    /// νRT, νLT, νLR.
    poisson: [f64; 3],
    /// GRT, GLT, GLR, MPa.
    shear: [f64; 3],
    /// Along the grain, across it, W/(m·K).
    conductivity: [f64; 2],
    /// Where the elastic constants were measured; empty: only an example.
    source: &'static str,
}

const LOCAL: [Local; 4] = [
    Local {
        name: "Oak",
        color: [168, 128, 84],
        density: 750.0,
        young: [11_000.0, 1700.0, 900.0],
        poisson: [0.56, 0.45, 0.35],
        shear: [300.0, 890.0, 980.0],
        conductivity: [0.35, 0.18],
        source: "",
    },
    Local {
        name: "Beech",
        color: [204, 160, 116],
        density: 720.0,
        young: [10_560.0, 1510.0, 730.0],
        poisson: [0.61, 0.58, 0.43],
        shear: [380.0, 930.0, 1240.0],
        conductivity: [0.33, 0.17],
        source: BEECH,
    },
    Local {
        name: "Pine",
        color: [222, 190, 140],
        density: 520.0,
        young: [9000.0, 900.0, 500.0],
        poisson: [0.47, 0.42, 0.38],
        shear: [60.0, 700.0, 800.0],
        conductivity: [0.26, 0.13],
        source: "",
    },
    Local {
        name: "Spruce",
        color: [230, 206, 162],
        density: 450.0,
        young: [12_800.0, 625.0, 397.0],
        poisson: [0.48, 0.45, 0.36],
        shear: [53.0, 587.0, 617.0],
        conductivity: [0.24, 0.12],
        source: SPRUCE,
    },
];

const CLEAR: &str = "Clear wood without knots at about 12 % moisture; material x along the grain, y radial, z tangential";

pub(super) fn materials() -> Vec<Material> {
    LOCAL
        .iter()
        .map(local)
        .chain(WOODS.iter().map(measured))
        .collect()
}

fn measured(w: &Wood) -> Material {
    let [bending, along, across] = w.strength;
    let [tangential, radial] = w.across;
    // The modulus from bending holds the shear of the beam: the handbook adds
    // a tenth.
    let young = (1.1 * w.young).round();
    let of = |share: f64| (young * share).round();
    let [shear, pulled_across] = w.weak;
    let g = grade(Family::Wood, "Wood", w.name, w.color)
        .about(&format!("{}. {CLEAR}", w.about))
        .from(&format!("{HANDBOOK}, table 4-3a"))
        .density((w.gravity * 1120.0).round())
        .note("Specific gravity of the dry mass, with 12 % of water")
        .compressive(along)
        .note("Typical value, along the grain")
        .put(Slot::CompressiveX, along)
        .put(Slot::CompressiveY, across)
        .note(PRESSED_ACROSS)
        .put(Slot::CompressiveZ, across)
        .note(PRESSED_ACROSS)
        .put(Slot::ShearStrengthXz, shear)
        .put(Slot::ShearStrengthXy, shear)
        .from(&format!("{HANDBOOK}, table 4-1 to 4-3a"))
        .orthotropic(
            [young, of(radial), of(tangential)],
            w.poisson,
            w.shear
                .map(|share| of(if share > 0.0 { share } else { ROLLING })),
        );
    let g = match pulled_across > 0.0 {
        true => g
            .put(Slot::TensileY, pulled_across)
            .note(NOT_APART)
            .put(Slot::TensileZ, pulled_across)
            .note(NOT_APART),
        false => g,
    };
    let g = g
        .estimated(&format!("The bending strength, a low estimate for clear wood: {HANDBOOK}, table 4-3a"))
        .put(Slot::TensileX, bending)
        .estimated(&format!("{ROLLING_STRENGTH} of the strength in shear along the grain, the least of a few tests: {HANDBOOK}"))
        .put(Slot::ShearStrengthYz, (10.0 * ROLLING_STRENGTH * shear).round() / 10.0);
    let g = match w.shear[0] > 0.0 {
        true => g,
        false => g
            .estimated(
                "0.011 of the modulus along the grain, the least of the hardwoods in the table",
            )
            .put(Slot::ShearYz, of(ROLLING)),
    };
    g.example()
        .expansion_axes([4.0, 25.0, 35.0])
        .conductivity_axes([0.33, 0.16, 0.16])
        .heat_capacity(1700.0)
        .done()
}

fn local(w: &Local) -> Material {
    let [along, across] = w.conductivity;
    grade(Family::Wood, "Wood", w.name, w.color)
        .about(&format!(
            "{CLEAR}. The strength depends on the direction and is not given"
        ))
        .density(w.density)
        .example()
        .with_source(w.source)
        .orthotropic(w.young, w.poisson, w.shear)
        .example()
        .expansion_axes([5.0, 30.0, 40.0])
        .conductivity_axes([along, across, across])
        .heat_capacity(1700.0)
        .done()
}
