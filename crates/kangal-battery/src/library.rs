// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cells of common sizes with where their numbers come from. They are what
//! was measured on one make of its size: another make differs, and an old
//! cell differs from a new one.

use crate::cell::{Cell, Lag};
use crate::curve::{Curve, Map};
use crate::layers::{self, Layers};
use crate::{open, ZERO};

/// A cell with its size and its sources.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    /// Its name in files; it never changes.
    pub id: &'static str,
    pub cell: Cell,
    /// Diameter and height, mm.
    pub size: [f64; 2],
    /// kg.
    pub mass: f64,
    /// Where the numbers come from.
    pub source: &'static str,
    /// Which of them are not measured on this cell, or missing.
    pub lacks: &'static str,
}

/// The names in files of the cells there are.
pub const IDS: &[&str] = &["power_18650", "energy_21700", "iron_26650"];

/// The cell `id`.
pub fn known(id: &str) -> Option<Known> {
    match id {
        "power_18650" => Some(power_18650()),
        "energy_21700" => Some(energy_21700()),
        "iron_26650" => Some(iron_26650()),
        _ => None,
    }
}

const CHARGES: [f64; 9] = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9];
/// °C.
const WARMTHS: [f64; 3] = [5.0, 25.0, 40.0];

fn over_charge(rows: [[f64; 9]; 3]) -> Map {
    let row = |(t, r): (f64, [f64; 9])| {
        let points = CHARGES.iter().zip(r).map(|(c, v)| [*c, v]);
        Some((t + ZERO, Curve::new(points.collect())?))
    };
    let rows: Option<Vec<_>> = WARMTHS.into_iter().zip(rows).map(row).collect();
    rows.and_then(Map::new).expect("the table rises")
}

/// The product of two tables: a time from a resistance and a capacitance.
fn times(a: [[f64; 9]; 3], b: [[f64; 9]; 3]) -> [[f64; 9]; 3] {
    let mut out = a;
    for (row, other) in out.iter_mut().zip(b) {
        row.iter_mut().zip(other).for_each(|(v, o)| *v *= o);
    }
    out
}

/// A 2.8 Ah cell for high currents. Resistances and capacitances: pulses of
/// discharge at 5, 25 and 40 °C.
fn power_18650() -> Known {
    const SERIES: [[f64; 9]; 3] = [
        [
            0.0271, 0.0263, 0.0264, 0.0269, 0.0272, 0.0273, 0.0283, 0.0305, 0.0313,
        ],
        [
            0.0191, 0.0170, 0.0165, 0.0170, 0.0173, 0.0174, 0.0173, 0.0179, 0.0184,
        ],
        [
            0.0141, 0.0132, 0.0135, 0.0137, 0.0132, 0.0130, 0.0130, 0.0142, 0.0138,
        ],
    ];
    const R1: [[f64; 9]; 3] = [
        [
            0.0308, 0.0219, 0.0230, 0.0216, 0.0178, 0.0152, 0.0134, 0.0183, 0.0215,
        ],
        [
            0.0128, 0.0083, 0.0106, 0.0106, 0.0077, 0.0073, 0.0085, 0.0106, 0.0106,
        ],
        [
            0.0169, 0.0094, 0.0092, 0.0101, 0.0082, 0.0068, 0.0094, 0.0085, 0.0074,
        ],
    ];
    const C1: [[f64; 9]; 3] = [
        [
            1173.0, 1412.0, 1573.0, 1197.0, 819.0, 646.0, 775.0, 959.0, 999.0,
        ],
        [
            2345.0, 1844.0, 2187.0, 1833.0, 1408.0, 1192.0, 1375.0, 1953.0, 1874.0,
        ],
        [
            2955.0, 2871.0, 3330.0, 2264.0, 1705.0, 1995.0, 2733.0, 2367.0, 1858.0,
        ],
    ];
    const R2: [[f64; 9]; 3] = [
        [
            0.0196, 0.0211, 0.0225, 0.0154, 0.0130, 0.0190, 0.0325, 0.0397, 0.0180,
        ],
        [
            0.0101, 0.0080, 0.0101, 0.0069, 0.0063, 0.0121, 0.0193, 0.0125, 0.0056,
        ],
        [
            0.0086, 0.0052, 0.0045, 0.0033, 0.0031, 0.0054, 0.0079, 0.0051, 0.0044,
        ],
    ];
    const C2: [[f64; 9]; 3] = [
        [
            21970.0, 33364.0, 42927.0, 40665.0, 33119.0, 23145.0, 15821.0, 11399.0, 24522.0,
        ],
        [
            21935.0, 19192.0, 29387.0, 36820.0, 30551.0, 35108.0, 24324.0, 19786.0, 90703.0,
        ],
        [
            162380.0, 184930.0, 178230.0, 133110.0, 90442.0, 63078.0, 48266.0, 55187.0, 104600.0,
        ],
    ];
    let lag = |r: [[f64; 9]; 3], c: [[f64; 9]; 3]| Lag {
        resistance: over_charge(r),
        time: over_charge(times(r, c)),
    };
    Known {
        id: "power_18650",
        cell: Cell {
            name: "18650, power, nickel-rich".into(),
            capacity: 2.8,
            open: open::nickel_rich_cell(),
            entropy: Curve::constant(0.0),
            series: over_charge(SERIES),
            lags: vec![lag(R1, C1), lag(R2, C2)],
            heat_capacity: 56.3,
            inside: 0.41,
            lowest: 2.5,
            highest: 4.2,
            most_current: Some(35.0),
            hottest: ZERO + 60.0,
            measured: Some([ZERO + 5.0, ZERO + 40.0]),
        },
        size: [18.6, 65.2],
        mass: 0.046,
        source: "Batteries 10 (2024) 248, tables 1, 3 and A1: resistances, capacity, heat \
                 capacity, inner thermal resistance, limits",
        lacks: "the open voltage is that of another cell with a nickel-rich electrode, so it \
                gives 2 to 5 % more charge than was measured at half to three times its capacity \
                in an hour; the heat of entropy is not known and left out",
    }
}

/// A 5 Ah cell for much energy, worked out from its published layers.
fn energy_21700() -> Known {
    let like = Cell {
        name: "21700, energy, nickel-rich".into(),
        capacity: 5.0,
        open: open::nickel_rich_cell(),
        entropy: Curve::constant(0.0),
        series: Map::constant(0.02),
        lags: Vec::new(),
        heat_capacity: 62.0,
        inside: 0.6,
        lowest: 2.5,
        highest: 4.2,
        most_current: None,
        hottest: ZERO + 60.0,
        measured: None,
    };
    let answers = layers::as_circuit(&Layers::published(), layers::MEASURED_AT, like);
    Known {
        id: "energy_21700",
        cell: answers.expect("the published layers make a cell"),
        size: [21.0, 70.0],
        mass: 0.0684,
        source: "C.-H. Chen et al., J. Electrochem. Soc. 167 (2020) 080534: layers, open voltage, \
                 mass; the resistances are worked out from those layers",
        lacks: "resistances at 25 °C only, without foils and tabs; heat capacity and inner \
                thermal resistance are usual ones; the heat of entropy is not known and left out",
    }
}

/// A 2.3 Ah cell with iron phosphate for high currents, 2.1 Ah as measured.
fn iron_26650() -> Known {
    // 19.1 mohm at 5 °C and 8.2 mohm at 45 °C, between them by the same
    // factor for each step of 1/T.
    let [cold, warm] = [5.0 + ZERO, 45.0 + ZERO];
    let rate = (0.0191f64 / 0.0082).ln() / (1.0 / cold - 1.0 / warm);
    let at = |t: f64| {
        (
            t,
            Curve::constant(0.0082 * (rate * (1.0 / t - 1.0 / warm)).exp()),
        )
    };
    let rows = (0..=8).map(|k| at(cold + 5.0 * f64::from(k))).collect();
    let open = vec![
        [0.0, 2.5],
        [0.03, 2.95],
        [0.06, 3.1],
        [0.1, 3.2],
        [0.15, 3.235],
        [0.2, 3.265],
        [0.3, 3.3],
        [0.4, 3.304],
        [0.55, 3.306],
        [0.65, 3.336],
        [0.7, 3.34],
        [0.95, 3.342],
        [0.98, 3.36],
        [1.0, 3.45],
    ];
    Known {
        id: "iron_26650",
        cell: Cell {
            name: "26650, power, iron phosphate".into(),
            capacity: 2.1,
            open: Curve::new(open).expect("the charges rise"),
            entropy: Curve::constant(0.0),
            series: Map::new(rows).expect("the temperatures rise"),
            lags: Vec::new(),
            heat_capacity: 67.2,
            inside: 1.94,
            lowest: 2.0,
            highest: 3.6,
            most_current: None,
            hottest: ZERO + 60.0,
            measured: Some([cold, warm]),
        },
        size: [26.0, 65.0],
        mass: 0.076,
        source: "X. Lin et al., J. Power Sources 257 (2014) 1: resistance, capacity, thermal \
                 numbers; doi 10.3390/batteries13010002: the two flat parts of the open voltage",
        lacks:
            "the ends of the open voltage below 30 % and above 95 % charge are usual ones; what \
                answers slowly is left out, so the voltage under a long load reads too high; the \
                heat of entropy is not known and left out",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cell_can_be_computed() {
        for id in IDS {
            let k = known(id).unwrap();
            assert_eq!(k.id, *id);
            k.cell.check().unwrap();
            // Between 2000 and 3500 kg/m³.
            let volume = std::f64::consts::PI / 4.0 * k.size[0].powi(2) * k.size[1] * 1e-9;
            assert!((2000.0..3500.0).contains(&(k.mass / volume)), "{id}");
        }
        assert!(known("other").is_none());
    }
}
