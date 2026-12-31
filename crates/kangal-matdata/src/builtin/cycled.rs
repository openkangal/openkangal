// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metals whose strain life was fitted here to published tests, and the S-N
//! curve every strain life brings with it (docs/design/material-data.md,
//! "Curves").

use super::grade::{grade, Grade};
use crate::curve::{AfterLast, CurveAt, SnCurves, StressMeasure};
use crate::material::{Family, Material};
use crate::unit::Unit;
use crate::value::Quality;

const TESTS: &str = "Fitted to the tests of NASA TN D-1574 (1963), table III";
const TABLE: &str = "NASA TN D-1574 (1963), table II";
const MEAN: &str = "measured mean of the bars tested";
const KSI: f64 = 6.894_757;

/// One state of a metal in the report.
struct Tested {
    name: &'static str,
    group: &'static str,
    about: &'static str,
    also: &'static str,
    color: [u8; 3],
    /// kg/m³: of the alloy, not from the report.
    density: f64,
    /// 1000 ksi.
    young: f64,
    poisson: f64,
    /// 0.2 % proof stress and tensile strength, ksi.
    strength: [f64; 2],
    /// Strength coefficient (MPa) and exponent, ductility coefficient and
    /// exponent.
    life: [f64; 4],
    /// Number of tests, fewest and most cycles.
    span: (usize, &'static str),
    /// Expansion 1e-6/K, conductivity W/(m·K), heat capacity J/(kg·K): usual
    /// values of the kind of alloy.
    heat: [f64; 3],
}

const LOW_ALLOY: [f64; 3] = [12.0, 42.0, 470.0];

const ALL: &[Tested] = &[
    Tested {
        name: "Steel 4130, 895 MPa",
        group: "Machine steels",
        about: "Chromium molybdenum steel, quenched and tempered at 649 \u{b0}C, about 26 HRC",
        also: "AISI 4130, UNS G41300; 25CrMo4 is close to it but not the same",
        color: [148, 152, 160],
        density: 7850.0,
        young: 32.0,
        poisson: 0.29,
        strength: [113.0, 130.0],
        life: [1276.0, -0.0785, 0.867, -0.625],
        span: (19, "12 to 329 000"),
        heat: LOW_ALLOY,
    },
    Tested {
        name: "Steel 4130, 1430 MPa",
        group: "Machine steels",
        about: "Chromium molybdenum steel, quenched and tempered at 399 \u{b0}C, about 40 HRC",
        also: "",
        color: [142, 146, 154],
        density: 7850.0,
        young: 29.0,
        poisson: 0.28,
        strength: [197.0, 207.0],
        life: [1700.0, -0.0812, 0.706, -0.644],
        span: (13, "4 to 884 000"),
        heat: LOW_ALLOY,
    },
    Tested {
        name: "Steel 4340, annealed",
        group: "Machine steels",
        about: "Nickel chromium molybdenum steel, hot rolled and annealed, about 23 HRC",
        also: "",
        color: [146, 150, 158],
        density: 7850.0,
        young: 28.0,
        poisson: 0.32,
        strength: [92.0, 120.0],
        life: [1205.0, -0.0951, 0.459, -0.539],
        span: (11, "7 to 524 000"),
        heat: LOW_ALLOY,
    },
    Tested {
        name: "Aluminium 5456-H311",
        group: "Aluminium alloys",
        about: "Strongest of the weldable alloys with magnesium; resists sea water. 5083 is close to it but weaker",
        also: "EN AW-5456, AlMg5Mn1, UNS A95456",
        color: [204, 207, 211],
        density: 2660.0,
        young: 10.0,
        poisson: 0.33,
        strength: [34.0, 58.0],
        life: [701.0, -0.1014, 0.391, -0.651],
        span: (13, "7 to 917 000"),
        heat: [23.9, 117.0, 900.0],
    },
    Tested {
        name: "Aluminium 1100",
        group: "Aluminium alloys",
        about: "Commercially pure aluminium, bar as received; soft, hardens much when cycled",
        also: "EN AW-1100, Al99.0Cu, UNS A91100",
        color: [210, 213, 217],
        density: 2710.0,
        young: 10.0,
        poisson: 0.33,
        strength: [14.0, 16.0],
        life: [159.0, -0.0919, 0.867, -0.596],
        span: (14, "2 to 417 000"),
        heat: [23.6, 220.0, 900.0],
    },
];

pub(super) fn materials() -> Vec<Material> {
    ALL.iter().map(|t| written(t).done()).collect()
}

fn written(t: &Tested) -> Grade {
    let mpa = |ksi: f64| (ksi * KSI).round();
    let [yields, tensile] = t.strength.map(mpa);
    let [strength, falling, ductility, softening] = t.life;
    let (count, cycles) = t.span;
    let g = grade(Family::Metal, t.group, t.name, t.color).about(t.about);
    let g = match t.also {
        "" => g,
        names => g.also(names),
    };
    let [expansion, conductivity, heat_capacity] = t.heat;
    g.density(t.density)
        .from(TABLE)
        .young(mpa(t.young * 1000.0))
        .poisson(t.poisson)
        .usual(yields, tensile, MEAN)
        .from(TESTS)
        .strain_life([strength, falling], [ductility, softening])
        .note(&format!("{count} tests from {cycles} cycles"))
        .unchecked()
        .expansion(expansion)
        .conductivity(conductivity)
        .heat_capacity(heat_capacity)
}

/// Gives each metal that has a strain life but no S-N curve the one its
/// elastic line states: fully reversed, bars without a notch, polished. It
/// ends at a million cycles, as the tests did; beyond them nothing is said.
pub(super) fn give_curves(all: &mut [Material]) {
    for m in all.iter_mut().filter(|m| m.sn_curve.is_none()) {
        let Ok(life) = m.strain_life_at(crate::ROOM_TEMPERATURE) else {
            continue;
        };
        let stress = |n: f64| life.strength * (2.0 * n).powf(life.strength_exponent);
        let point = |n: f64| [n, (stress(n) * 10.0).round() / 10.0];
        m.sn_curve = Some(SnCurves {
            stress: StressMeasure::Amplitude,
            stress_ratio: Some(-1.0),
            unit: Unit::MPa,
            after_last: AfterLast::Refuse,
            curves: vec![CurveAt::any(&[point(1e3), point(1e6)])],
            quality: Quality::Estimated,
            source: "The elastic line of the strain life of this material, equation of Basquin"
                .into(),
            note:
                "Polished bars without a notch, half of them broken; a rough surface and a large \
                   section bear less"
                    .into(),
        });
    }
}
