// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solder: how many cycles of use a test of temperature cycles stands for
//! (docs/design/boards.md, "Solder"; the rules are in `kangal-boards`).

use crate::{choice, doubts, output, value, Against, Formula, Given, Proposed, Unit};
use kangal_boards::solder::{Swing, Transfer};

/// In the order of `Transfer::ALL`.
const RULES: &[&str] = &[
    "Tin and lead (Norris, Landzberg 1969)",
    "Tin, silver, copper (Pan and others 2005)",
    "Tin, silver, copper (Vasudevan, Fan 2008)",
    "Tin, silver, copper, mean temperature (Osterman 2018)",
];

const DAYS: f64 = 365.25;

fn swing(g: &Given, [high, wide, per_day, dwell]: [&str; 4]) -> Swing {
    Swing {
        low: g.get(high) - g.get(wide),
        high: g.get(high),
        per_day: g.get(per_day),
        dwell: g.get(dwell),
    }
}

fn carried(g: &Given) -> Vec<f64> {
    let tested = swing(g, ["test_high", "test_swing", "test_per_day", "test_dwell"]);
    let used = swing(g, ["use_high", "use_swing", "use_per_day", "use_dwell"]);
    let rule = Transfer::ALL.get(g.choice("rule"));
    let Some(Ok(factor)) = rule.map(|r| r.factor(&tested, &used)) else {
        return Vec::new();
    };
    let cycles = factor * g.get("survived");
    vec![factor, cycles, cycles / used.per_day / DAYS]
}

const fn number(id: &'static str, name: &'static str, usual: f64) -> crate::Input {
    value(id, name, Unit::Number, usual, Proposed::Usual)
}

pub(crate) const FORMULAS: &[Formula] = &[Formula {
    id: "solder_test",
    name: "Solder joints: from a test to use",
    written: "factor = (dTt / dTu)^n (fu / ft)^m exp(E (1 / Tu - 1 / Tt));  cycles in use = factor * cycles of the test",
    source: "K. Norris and A. Landzberg, IBM Journal of Research and Development 13 (1969) 266; values by N. Pan and others (2005), V. Vasudevan and X. Fan (2008), M. Osterman (2018)",
    assumes: &[
        "The joints fail by the same creep and fatigue in the test and in use",
        "The board and its parts are those of the test",
        "Both swings are of the joint itself, not of the air",
    ],
    inputs: &[
        choice("rule", "Solder and rule", RULES),
        number("survived", "Cycles the test was passed for", 1000.0),
        number("test_high", "Test: highest temperature, °C", 100.0).or_zero(),
        number("test_swing", "Test: swing, K", 100.0),
        number("test_per_day", "Test: cycles a day", 24.0),
        number("test_dwell", "Test: minutes at the hot end", 10.0),
        number("use_high", "Use: highest temperature, °C", 60.0).or_zero(),
        number("use_swing", "Use: swing, K", 40.0),
        number("use_per_day", "Use: cycles a day", 1.0),
        number("use_dwell", "Use: minutes at the hot end", 600.0),
    ],
    outputs: &[
        output("Cycles of use for one of the test", Unit::Number, Against::Nothing),
        output("Cycles in use", Unit::Number, Against::Nothing),
        output("Years in use", Unit::Number, Against::Nothing),
    ],
    usual_difference: 50.0,
    compute: carried,
    broken: |g| {
        doubts(&[
            (
                g.get("test_high") > 125.0,
                "Hotter than 125 °C the solder ages in the test as it never does in use",
            ),
            (
                g.get("test_high") - g.get("test_swing") < -40.0,
                "Below -40 °C the solder fails in another way",
            ),
            (
                g.get("test_swing") < g.get("use_swing"),
                "The swing of the test is smaller than that of the use",
            ),
        ])
    },
}];
