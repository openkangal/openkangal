// SPDX-License-Identifier: AGPL-3.0-or-later
//! Waves on open water, what they do to an upright pile, and a line that lies partly on the
//! ground (docs/design/floating.md, "By formula"; the formulas are in `kangal-float`).

use crate::{doubts, output, value, Against, Formula, Given, Input, Proposed, Unit};
use kangal_float::line::Line;
use kangal_float::pile::{most, wide, Pile};
use kangal_float::sea::{wave_number, Sea, G};
use std::f64::consts::TAU;

/// m in a mm, and the other way round.
const MM: f64 = 1e-3;
const M: f64 = 1e3;

const fn number(id: &'static str, name: &'static str, usual: f64) -> Input {
    value(id, name, Unit::Number, usual, Proposed::Usual)
}

const fn long(id: &'static str, name: &'static str, usual: f64) -> Input {
    value(id, name, Unit::Length, usual, Proposed::Usual)
}

const DEEP: Input = long("deep", "Depth of the water", 20_000.0);
const PERIOD: Input = number("period", "Period of the wave, s", 10.0);

fn wave(g: &Given) -> Vec<f64> {
    let period = g.get("period");
    let length = TAU / wave_number(TAU / period, g.get("deep") * MM, G);
    vec![length, length / period]
}

fn sea(g: &Given) -> Vec<f64> {
    let of = Sea {
        height: g.get("height") * MM,
        peak: g.get("peak"),
        sharp: g.get("sharp"),
    };
    let w = of.waves(G);
    vec![w.crossing, w.mean, w.size]
}

fn pile(g: &Given) -> Pile {
    Pile {
        diameter: g.get("diameter") * MM,
        deep: g.get("deep") * MM,
        height: g.get("height") * MM,
        period: g.get("period"),
        density: g.get("density"),
        drag: g.get("drag"),
        inertia: g.get("inertia"),
        g: G,
    }
}

fn on_pile(g: &Given) -> Vec<f64> {
    let p = pile(g).pushed();
    let [force, turn] = most(p.drag[0], p.inertia[0]);
    let [moment, _] = most(p.drag[1], p.inertia[1]);
    vec![force, moment, turn]
}

fn wide_pile(g: &Given) -> Vec<f64> {
    let own = pile(g);
    let turn = 0.5 * own.diameter * own.wave_number();
    let Some(inertia) = wide(turn) else {
        return Vec::new();
    };
    let p = Pile {
        inertia,
        drag: 0.0,
        ..own
    };
    let p = p.pushed();
    vec![inertia, p.inertia[0], p.inertia[1]]
}

fn line(g: &Given) -> Vec<f64> {
    let line = Line {
        length: g.get("length") * MM,
        weight: g.get("weight"),
        height: g.get("height") * MM,
    };
    match line.hangs(g.get("pull")) {
        Some(h) => vec![M * h.away, M * h.hanging, h.pull, h.stiff / M],
        None => Vec::new(),
    }
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "water_wave",
        name: "Wave on open water",
        written: "(2 pi / T)^2 = g k tanh(k d),  length = 2 pi / k",
        source: "G. B. Airy (1845)",
        assumes: &[
            "The wave is low beside its length and the depth",
            "The ground is level",
        ],
        inputs: &[PERIOD, DEEP],
        outputs: &[
            output("Length, m", Unit::Number, Against::Nothing),
            output("Speed of the crest, m/s", Unit::Number, Against::Nothing),
        ],
        usual_difference: 5.0,
        compute: wave,
        broken: |_| Vec::new(),
    },
    Formula {
        id: "sea_state",
        name: "Sea by its height and strongest period",
        written: "S = al g^2 / w^5 exp(-1.25 (wp / w)^4) s^r,  4 sqrt(m0) = height",
        source: "W. J. Pierson, L. Moskowitz (1964); K. Hasselmann and others (1973)",
        assumes: &["Wind waves of one sea, without a swell from elsewhere"],
        inputs: &[
            long(
                "height",
                "Mean of the highest third, trough to crest",
                3000.0,
            ),
            number("peak", "Strongest period, s", 10.0),
            number("sharp", "Peak s: 1 fully grown, 3.3 growing", 3.3),
        ],
        outputs: &[
            output(
                "Period between crossings, s",
                Unit::Number,
                Against::Nothing,
            ),
            output("Mean period, s", Unit::Number, Against::Nothing),
            output("al", Unit::Number, Against::Nothing),
        ],
        usual_difference: 10.0,
        compute: sea,
        broken: |g| {
            doubts(&[(
                !(1.0..=7.0).contains(&g.get("sharp")),
                "Measured seas have a peak from 1 to 7",
            )])
        },
    },
    Formula {
        id: "pile_in_waves",
        name: "Slender pile in waves",
        written: "f = d/2 Cd D |v| v + d Cm pi D^2/4 dv/dt, summed from the ground to the level",
        source: "J. R. Morison and others, Petroleum Transactions 189 (1950) 149",
        assumes: &[
            "An upright round pile stands still on the ground and reaches out of the water",
            "The wave is even and low: near its crest a steep one pushes harder",
            "No current; no wave breaks on it",
        ],
        inputs: &[
            long("diameter", "Diameter", 1000.0),
            DEEP,
            long("height", "Wave, trough to crest", 5000.0),
            PERIOD,
            value(
                "density",
                "Density of the water",
                Unit::Density,
                1025.0,
                Proposed::Usual,
            ),
            number("drag", "Cd: about 0.65 smooth, 1.05 rough", 1.05),
            number("inertia", "Cm: about 1.6 smooth, 1.2 rough", 1.2),
        ],
        outputs: &[
            output("Largest push", Unit::Force, Against::Nothing),
            output(
                "Largest moment about the ground",
                Unit::Moment,
                Against::Nothing,
            ),
            output(
                "After the crest by a turn of",
                Unit::Angle,
                Against::Nothing,
            ),
        ],
        usual_difference: 20.0,
        compute: on_pile,
        broken: |g| {
            let own = pile(g);
            let long = TAU / own.wave_number();
            doubts(&[
                (
                    own.diameter > 0.2 * long,
                    "So wide a pile throws the wave back: take the formula for a wide one",
                ),
                (
                    own.height > 0.78 * own.deep || own.height > 0.14 * long,
                    "So high a wave breaks",
                ),
            ])
        },
    },
    Formula {
        id: "wide_pile",
        name: "Wide pile in waves",
        written: "Cm = 4 / (pi (k a)^2 sqrt(J1'(k a)^2 + Y1'(k a)^2))",
        source: "R. C. MacCamy, R. A. Fuchs, Beach Erosion Board TM 69 (1954)",
        assumes: &[
            "An upright round pile from the ground out of the water",
            "The wave is low and is thrown back without loss; the drag is left out",
        ],
        inputs: &[
            long("diameter", "Diameter", 20_000.0),
            DEEP,
            long("height", "Wave, trough to crest", 2000.0),
            PERIOD,
            value(
                "density",
                "Density of the water",
                Unit::Density,
                1025.0,
                Proposed::Usual,
            ),
        ],
        outputs: &[
            output("Cm", Unit::Number, Against::Nothing),
            output("Largest push", Unit::Force, Against::Nothing),
            output(
                "Largest moment about the ground",
                Unit::Moment,
                Against::Nothing,
            ),
        ],
        usual_difference: 10.0,
        compute: wide_pile,
        broken: |g| {
            let own = pile(g);
            doubts(&[(
                own.diameter < 0.2 * TAU / own.wave_number(),
                "So slender a pile also feels the drag",
            )])
        },
    },
    Formula {
        id: "line_on_ground",
        name: "Heavy line partly on the ground",
        written: "l = sqrt(b^2 + 2 b P/w);  away = L - l + P/w acosh(1 + b w/P)",
        source: "The curve of a hanging chain",
        assumes: &[
            "The line does not stretch and lies on level ground without rubbing",
            "No current pushes it",
        ],
        inputs: &[
            long("length", "Length", 500_000.0),
            number("weight", "Weight in water, N/m", 1000.0),
            long("height", "Upper end over the ground", 100_000.0),
            value(
                "pull",
                "Level pull",
                Unit::Force,
                200_000.0,
                Proposed::Usual,
            ),
        ],
        outputs: &[
            output("Upper end from the anchor", Unit::Length, Against::Nothing),
            output("Length off the ground", Unit::Length, Against::Nothing),
            output("Pull at the upper end", Unit::Force, Against::Nothing),
            output("Pulls back by", Unit::Stiffness, Against::Nothing),
        ],
        usual_difference: 5.0,
        compute: line,
        broken: |_| Vec::new(),
    },
];
