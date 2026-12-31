// SPDX-License-Identifier: AGPL-3.0-or-later
//! The voltage an even gap of gas breaks through at (docs/design/electro.md,
//! "When a gas gap starts"; the laws are in `kangal-electro`).

use crate::{choice, doubts, output, value, Against, Formula, Given, Proposed, Unit};
use kangal_electro::gas::{even_gap, paschen_least, Filling, Gas};

const BAR: f64 = 10.0;
const KILO: f64 = 1e3;

fn filling(g: &Given) -> Filling {
    Filling {
        gas: match g.choice("gas") {
            0 => Gas::Air,
            _ => Gas::Typed {
                a: g.get("a"),
                b: g.get("b"),
                back: g.get("back"),
            },
        },
        pressure: BAR * g.get("pressure"),
        temperature: g.get("temperature"),
    }
}

fn breaks_through(g: &Given) -> Vec<f64> {
    let long = g.get("long");
    match even_gap(long, &filling(g)) {
        Some(volts) => vec![volts / KILO, volts / KILO / long],
        None => Vec::new(),
    }
}

/// kPa cm, as if at 20 °C.
fn product(g: &Given) -> f64 {
    let kpa = 1e3 * g.get("pressure") * 293.15 / g.get("temperature");
    kpa * g.get("long") / 10.0
}

const TYPED: &[usize] = &[1];

pub(crate) const FORMULAS: &[Formula] = &[Formula {
    id: "gas_gap",
    name: "Even gap filled with gas",
    written: "integral of a(E) over the gap = K;  by two constants: V = B p d / ln(A p d / ln(1 + 1 / g))",
    source: "Air: B. Korthauer and others, J. Phys. D 58 (2025) 235203; two constants: F. Paschen (1889), J. S. Townsend",
    assumes: &[
        "The field is even: flat faces with well rounded edges",
        "The gas is dry and clean",
        "Air: its voltages lie up to 10 % below measured ones",
    ],
    inputs: &[
        choice("gas", "Gas", &["Dry air", "By two constants"]),
        value("long", "Gap", Unit::Length, 1.0, Proposed::Usual),
        value("pressure", "Pressure, absolute", Unit::Stress, 0.1013, Proposed::Usual),
        value("temperature", "Temperature", Unit::Temperature, 293.15, Proposed::Usual),
        value("a", "A, 1/(kPa cm)", Unit::Number, 112.5, Proposed::Usual).only("gas", TYPED),
        value("b", "B, V/(kPa cm)", Unit::Number, 2737.5, Proposed::Usual).only("gas", TYPED),
        value("back", "Electrons back for each that comes in", Unit::Number, 0.01, Proposed::Usual)
            .only("gas", TYPED),
    ],
    outputs: &[
        output("Breaks through at, kV", Unit::Number, Against::Nothing),
        output("Field then, kV/mm", Unit::Number, Against::Nothing),
    ],
    usual_difference: 10.0,
    compute: breaks_through,
    broken: |g| {
        let air = g.choice("gas") == 0;
        let bar = BAR * g.get("pressure");
        let [_, least] = paschen_least(g.get("a"), g.get("b"), g.get("back"));
        doubts(&[
            (
                air && !(0.8..=1.25).contains(&bar),
                "The law of air was compared with measured gaps at 1 bar",
            ),
            (
                g.get("long") < 0.01,
                "In so small a gap the metal itself gives electrons: it breaks through sooner",
            ),
            (
                !air && product(g) < 3.0 * least,
                "So near the least voltage of the gas the surface of the electrodes decides",
            ),
        ])
    },
}];
