// SPDX-License-Identifier: AGPL-3.0-or-later
//! Inductances of bars and loops, and what coils hand over without a wire
//! (docs/design/electro.md, "By formula"; the formulas are in
//! `kangal-electro`).

use crate::{choice, doubts, output, value, Against, Formula, Given, Input, Proposed, Unit};
use kangal_electro::bars::{bar_alone, bars, handed_over, loops, thin_wires};

/// nH in a H.
const NANO: f64 = 1e9;

fn go_and_return(g: &Given) -> Vec<f64> {
    let bar = [g.get("wide"), g.get("thick"), g.get("long")];
    let at = match g.choice("beside") {
        0 => [0.0, bar[1] + g.get("gap"), 0.0],
        _ => [bar[0] + g.get("gap"), 0.0, 0.0],
    };
    let Some(own) = bar_alone(bar) else {
        return Vec::new();
    };
    let both = bars(bar, bar, at).unwrap_or_else(|| thin_wires(bar[2], at[0] + at[1]));
    vec![NANO * own, NANO * both, 2.0 * NANO * (own - both)]
}

fn two_loops(g: &Given) -> Vec<f64> {
    vec![NANO * loops(g.get("one"), g.get("two"), g.get("apart"), g.get("aside"))]
}

fn wireless(g: &Given) -> Vec<f64> {
    let k = g.get("coupling");
    let r = handed_over(k, [g.get("quality_1"), g.get("quality_2")]);
    if k > 1.0 {
        return Vec::new();
    }
    vec![100.0 * r.share, r.load, r.load * g.get("resistance")]
}

const fn long(id: &'static str, name: &'static str, usual: f64) -> Input {
    value(id, name, Unit::Length, usual, Proposed::Usual)
}

const fn number(id: &'static str, name: &'static str, usual: f64) -> Input {
    value(id, name, Unit::Number, usual, Proposed::Usual)
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "bar_inductance",
        name: "Two straight bars, there and back",
        written:
            "L = 2 (L1 - M);  M = u0 / (4 pi a b c d) times the sum of 64 terms over the corners",
        source: "C. Hoer, C. Love, J. Res. Nat. Bureau of Standards 69C (1965) 127, equation 14",
        assumes: &[
            "Both bars are alike, side by side, with nothing magnetic near",
            "The current is spread evenly over the section: at rest or slow",
            "What joins their ends is left out",
        ],
        inputs: &[
            long("long", "Length", 100.0),
            long("wide", "Width", 10.0),
            long("thick", "Thickness", 2.0),
            choice(
                "beside",
                "They face each other with",
                &["the wide sides", "the thin sides"],
            ),
            long("gap", "Gap between them", 5.0).or_zero(),
        ],
        outputs: &[
            output("Of one bar alone, nH", Unit::Number, Against::Nothing),
            output("Between the two, nH", Unit::Number, Against::Nothing),
            output("There and back, nH", Unit::Number, Against::Nothing),
        ],
        usual_difference: 5.0,
        compute: go_and_return,
        broken: |g| {
            let across = g.get("wide").max(g.get("thick")) + g.get("gap");
            doubts(&[(
                g.get("long") < 4.0 * across,
                "They are so short that what joins their ends counts as much",
            )])
        },
    },
    Formula {
        id: "loop_inductance",
        name: "Two round loops",
        written: "M = u0 / (4 pi) * double integral of ds1 ds2 / r",
        source: "F. Neumann (1845); J. D. Jackson, Classical Electrodynamics, section 5.17",
        assumes: &[
            "The wires are thin against the loops, which lie in planes side by side",
            "Nothing magnetic is near",
            "One turn each: with N1 and N2 turns it is N1 N2 times as much",
        ],
        inputs: &[
            long("one", "Radius of one", 100.0),
            long("two", "Radius of the other", 100.0),
            long("apart", "Distance of their planes", 100.0),
            long("aside", "Offset of their middles", 0.0).or_zero(),
        ],
        outputs: &[output(
            "Between the two, nH",
            Unit::Number,
            Against::Nothing,
        )],
        usual_difference: 5.0,
        compute: two_loops,
        broken: |g| {
            // Points on one loop are a hundredth of its radius apart.
            let near = 0.05 * g.get("one").max(g.get("two"));
            doubts(&[(
                g.get("apart") < near,
                "So near to each other the thickness of the wires counts",
            )])
        },
    },
    Formula {
        id: "wireless_share",
        name: "Charging without a wire",
        written: "u = k^2 Q1 Q2;  best share = u / (1 + sqrt(1 + u))^2;  load = R2 sqrt(1 + u)",
        source: "T. H. Truong and others, arXiv 2011.14215 (2020)",
        assumes: &[
            "Each coil has a capacitor in a row that is in tune with it",
            "Only the coils lose: what drives them and what rectifies is left out",
        ],
        inputs: &[
            number("coupling", "Coupling k = M / sqrt(L1 L2)", 0.2),
            number(
                "quality_1",
                "Quality of the sending coil, 2 pi f L / R",
                100.0,
            ),
            number("quality_2", "Quality of the receiving coil", 100.0),
            number("resistance", "Resistance of the receiving coil, ohm", 0.1),
        ],
        outputs: &[
            output("Arrives at best, %", Unit::Number, Against::Nothing),
            output(
                "Load for it over the resistance of the coil",
                Unit::Number,
                Against::Nothing,
            ),
            output("Load for it, ohm", Unit::Number, Against::Nothing),
        ],
        usual_difference: 5.0,
        compute: wireless,
        broken: |g| {
            let (one, two) = (g.get("quality_1"), g.get("quality_2"));
            doubts(&[(
                g.get("coupling") * (one * two).sqrt() > 10.0,
                "Coupled so closely the current has two peaks beside the tuned frequency: the \
                 control has to follow one of them",
            )])
        },
    },
];
