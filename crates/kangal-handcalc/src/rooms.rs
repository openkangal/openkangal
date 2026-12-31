// SPDX-License-Identifier: AGPL-3.0-or-later
//! Closed rooms: gas that carries a load as a spring, and one that empties
//! through a hole (docs/design/closed-rooms.md, "By formula").

use crate::{doubts, output, value, Against, Formula, Given, Input, Proposed, Unit};
use std::f64::consts::PI;

/// mm/s².
const G: f64 = 9806.65;
/// mm² in a m², which is also Pa in a MPa.
const MEGA: f64 = 1e6;

const fn number(id: &'static str, name: &'static str, usual: f64) -> Input {
    value(id, name, Unit::Number, usual, Proposed::Usual)
}

const fn pressure(id: &'static str, name: &'static str, usual: f64) -> Input {
    value(id, name, Unit::Stress, usual, Proposed::Usual)
}

const OUTSIDE: Input = pressure("outside", "Pressure outside, absolute", 0.101_325);

/// Stiffness at rest, the load it carries there, how fast this swings, and the
/// push with the spring pressed by `way`.
fn spring(g: &Given) -> Vec<f64> {
    let (area, long, way) = (g.get("area"), g.get("long"), g.get("way"));
    let (outside, power) = (g.get("outside"), g.get("power"));
    let full = outside + g.get("over");
    if way >= long {
        return Vec::new();
    }
    let stiff = power * full * area / long;
    let carries = g.get("over") * area;
    let mut out = vec![stiff, carries];
    // t from N and mm/s².
    let swings = (stiff * G / carries).sqrt() / (2.0 * PI);
    out.push(if carries > 0.0 { swings } else { 0.0 });
    let pressed = full * (long / (long - way)).powf(power);
    out.push((pressed - outside) * area);
    out
}

/// The part of the outflow that the exponent `k` stands for at the speed of
/// sound, and the lowest ratio of the pressures it holds to.
fn sonic(k: f64) -> [f64; 2] {
    let flow = (k * (2.0 / (k + 1.0)).powf((k + 1.0) / (k - 1.0))).sqrt();
    [flow, (2.0 / (k + 1.0)).powf(k / (k - 1.0))]
}

/// The gas leaves with the exponent of air.
const AIR: f64 = 1.4;

fn empties(g: &Given) -> Vec<f64> {
    let outside = g.get("outside");
    let full = outside + g.get("over");
    let [flow, ratio] = sonic(AIR);
    // m³, m² and m/s give seconds.
    let speed = (g.get("constant") * g.get("warmth")).sqrt();
    let hole = g.get("jet") * g.get("hole") / MEGA;
    let time = 1e-3 * g.get("volume") / (hole * flow * speed);
    let until = outside / ratio;
    if until >= full {
        return Vec::new();
    }
    let slow = time * (full / until).ln();
    // P = P0 (1 + (k - 1)/2 t/tau)^(-2 k/(k - 1))
    let part = (full / until).powf((AIR - 1.0) / (2.0 * AIR));
    let quick = time * 2.0 / (AIR - 1.0) * (part - 1.0);
    vec![time, until - outside, slow, quick]
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "gas_spring",
        name: "Gas as a spring",
        written: "k = n P A / L,  f = sqrt(k / m) / (2 pi),  F = A (P (L / (L - x))^n - Pa)",
        source: "The law P V^n = constant",
        assumes: &[
            "The area that presses stays the same, as under a piston",
            "No gas gets out, and the walls do not give way",
        ],
        inputs: &[
            value(
                "area",
                "Area it presses on",
                Unit::Area,
                10_000.0,
                Proposed::Usual,
            ),
            value(
                "long",
                "Height of the gas at rest",
                Unit::Length,
                200.0,
                Proposed::Usual,
            ),
            pressure("over", "Pressure above that outside, at rest", 0.5),
            OUTSIDE,
            number("power", "Exponent: 1 slowly, 1.4 quickly", 1.4),
            value("way", "Pressed by", Unit::Length, 50.0, Proposed::Usual),
        ],
        outputs: &[
            output("Stiffness at rest", Unit::Stiffness, Against::Nothing),
            output("Load it carries at rest", Unit::Force, Against::Nothing),
            output("This load swings at", Unit::Frequency, Against::Nothing),
            output("Push when pressed", Unit::Force, Against::Nothing),
        ],
        usual_difference: 10.0,
        compute: spring,
        broken: |g| {
            doubts(&[
                (
                    g.get("way") > 0.5 * g.get("long"),
                    "Pressed so far the walls and stops take part",
                ),
                (
                    !(1.0..=1.67).contains(&g.get("power")),
                    "No gas has such an exponent",
                ),
            ])
        },
    },
    Formula {
        id: "room_empties",
        name: "Room that empties through a hole",
        written:
            "tau = V / (Cd A 0.6847 sqrt(R T));  P = P0 exp(-t/tau)  or  P0 (1 + 0.2 t/tau)^-7",
        source: "Flow at the speed of sound through a nozzle, exponent 1.4",
        assumes: &[
            "The hole has a sharp edge and no pipe behind it",
            "The room keeps its volume",
            "Counted while the jet is as fast as sound",
        ],
        inputs: &[
            number("volume", "Volume, l", 1.0),
            value("hole", "Area of the hole", Unit::Area, 1.0, Proposed::Usual),
            number("jet", "Part of it the jet fills", 0.6),
            pressure("over", "Pressure above that outside, at first", 0.5),
            OUTSIDE,
            value(
                "warmth",
                "Temperature of the gas",
                Unit::Temperature,
                293.15,
                Proposed::Usual,
            ),
            number("constant", "Gas constant, J/(kg K)", 287.05),
        ],
        outputs: &[
            output("tau, s", Unit::Number, Against::Nothing),
            output(
                "The jet is slower than sound below, above outside",
                Unit::Stress,
                Against::Nothing,
            ),
            output(
                "Until then, s, when the gas keeps its warmth",
                Unit::Number,
                Against::Nothing,
            ),
            output(
                "Until then, s, when no heat gets in",
                Unit::Number,
                Against::Nothing,
            ),
        ],
        usual_difference: 10.0,
        compute: empties,
        broken: |g| doubts(&[(g.get("jet") > 1.0, "The jet cannot fill more than the hole")]),
    },
];
