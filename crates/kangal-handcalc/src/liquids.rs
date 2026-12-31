// SPDX-License-Identifier: AGPL-3.0-or-later
//! Liquid and gas together: a column on shut in gas, a weir, bubbles as a share, grains that
//! settle, and a front that boils or melts (docs/design/flow-two-fluids.md, "By formula").

use crate::{doubts, output, value, Against, Formula, Given, Input, Proposed, Unit};
use kangal_heat::hand::erfc;
use std::f64::consts::PI;

/// m/s².
const G: f64 = 9.806_65;
/// m in a mm.
const MM: f64 = 1e-3;
/// Pa in a MPa.
const MEGA: f64 = 1e6;

const fn number(id: &'static str, name: &'static str, usual: f64) -> Input {
    value(id, name, Unit::Number, usual, Proposed::Usual)
}

const fn long(id: &'static str, name: &'static str, usual: f64) -> Input {
    value(id, name, Unit::Length, usual, Proposed::Usual)
}

const fn thick(name: &'static str, usual: f64) -> Input {
    value("density", name, Unit::Density, usual, Proposed::Usual)
}

fn column(g: &Given) -> Vec<f64> {
    let (long, gas) = (g.get("column") * MM, g.get("pocket") * MM);
    let stiff = g.get("power") * g.get("pressure") * MEGA;
    let omega = (stiff / (g.get("density") * long * gas)).sqrt();
    vec![omega / (2.0 * PI), 2.0 * PI / omega]
}

/// l/s over the weir, and the depth on it in mm.
fn weir(g: &Given) -> Vec<f64> {
    let head = g.get("head") * MM;
    let flow = g.get("share") * (2.0 / 3.0_f64).powf(1.5) * G.sqrt() * head.powf(1.5);
    let whole = flow * g.get("wide") * MM;
    vec![1e3 * whole, (flow * flow / G).cbrt() / MM]
}

fn bubbles(g: &Given) -> Vec<f64> {
    let gas = g.get("gas");
    let share = gas / (g.get("profile") * (gas + g.get("liquid")) + g.get("slip"));
    vec![100.0 * share]
}

/// The speed at which one ball sinks, m/s, and its Reynolds number.
fn sinks(g: &Given) -> (f64, f64) {
    let (size, density) = (g.get("size") * MM, g.get("density"));
    let viscosity = g.get("viscosity") * MM;
    let slow = (g.get("heavy") - density).abs() * G * size * size / (18.0 * viscosity);
    let reynolds = |v: f64| density * v * size / viscosity;
    // The drag of Schiller and Naumann grows with the speed, so there is one crossing.
    let (mut low, mut high) = (0.0, slow);
    for _ in 0..100 {
        let v = 0.5 * (low + high);
        if v * (1.0 + 0.15 * reynolds(v).powf(0.687)) < slow {
            low = v;
        } else {
            high = v;
        }
    }
    let v = 0.5 * (low + high);
    (v, reynolds(v))
}

fn settling(g: &Given) -> Vec<f64> {
    let crowd = 1.0 - g.get("crowd") / 100.0;
    if !(0.0..=1.0).contains(&crowd) {
        return Vec::new();
    }
    let (v, reynolds) = sinks(g);
    vec![v / MM, v * crowd.powf(2.65) / MM, reynolds]
}

/// `b` with `b exp(b²) erf(b) = heat / √π`.
fn front_number(heat: f64) -> f64 {
    let (mut low, mut high) = (0.0_f64, 6.0_f64);
    for _ in 0..100 {
        let b = 0.5 * (low + high);
        if b * (b * b).exp() * (1.0 - erfc(b)) < heat / PI.sqrt() {
            low = b;
        } else {
            high = b;
        }
    }
    0.5 * (low + high)
}

fn front(g: &Given) -> Vec<f64> {
    let (density, capacity) = (g.get("density"), g.get("capacity"));
    let spreads = g.get("conductivity") / (density * capacity);
    let b = front_number(capacity * g.get("hotter") / (1e3 * g.get("latent")));
    let time = g.get("time");
    let runs = b * (spreads / time).sqrt();
    vec![2.0 * b * (spreads * time).sqrt() / MM, runs / MM, b]
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "gas_cushion",
        name: "Column of liquid on shut in gas",
        written: "omega = sqrt(n p / (density L L0))",
        source: "Newton's law with p V^n = const, for small swings",
        assumes: &[
            "The column moves as one, in a pipe of one width",
            "The swing is small beside the length of the gas",
            "Nothing rubs",
        ],
        inputs: &[
            long("column", "Length of the liquid", 2000.0),
            long("pocket", "Length of the gas", 500.0),
            value("pressure", "Pressure of the gas, absolute", Unit::Stress, 0.101_325, Proposed::Usual),
            number("power", "Power n: 1 slow, 1.4 quick (air)", 1.4),
            thick("Density of the liquid", 998.0),
        ],
        outputs: &[
            output("Swings", Unit::Frequency, Against::FirstFrequency),
            output("One swing takes, s", Unit::Number, Against::Nothing),
        ],
        usual_difference: 5.0,
        compute: column,
        broken: |g| {
            doubts(&[(
                !(1.0..=1.67).contains(&g.get("power")),
                "The power of a gas lies between 1 and 1.67",
            )])
        },
    },
    Formula {
        id: "weir",
        name: "Water over a broad weir",
        written: "Q = c (2/3)^1.5 sqrt(g) b H^1.5;  depth on it = (q^2 / g)^(1/3)",
        source: "Energy kept up to the smallest depth on the weir",
        assumes: &[
            "The weir is long along the flow and its sides are upright",
            "The water behind it does not reach back over it",
            "The water before it stands nearly still",
        ],
        inputs: &[
            long("head", "Level before it, over the weir", 200.0),
            long("wide", "Width", 1000.0),
            number("share", "Share c of the flow without loss", 0.95),
        ],
        outputs: &[
            output("Flow, l/s", Unit::Number, Against::Nothing),
            output("Depth on the weir", Unit::Length, Against::Nothing),
        ],
        usual_difference: 10.0,
        compute: weir,
        broken: |g| {
            doubts(&[
                (g.get("share") > 1.0, "No more can pass than without loss"),
                (g.get("head") < 20.0, "So thin a layer is held by its surface"),
            ])
        },
    },
    Formula {
        id: "bubble_share",
        name: "Share of bubbles in a pipe",
        written: "a = jg / (c0 (jg + jl) + v)",
        source: "N. Zuber, J. Findlay, J. Heat Transfer 87 (1965) 453",
        assumes: &[
            "The flow goes up and is settled over the length of the pipe",
            "c0 and v are numbers of measurements with the same fluids and pipe: the usual ones here are only examples",
        ],
        inputs: &[
            number("gas", "Gas, volume a second over the section, m/s", 0.1),
            number("liquid", "Liquid, the same, m/s", 1.0),
            number("profile", "c0, for the middle being faster", 1.2),
            number("slip", "v, bubbles ahead of the flow, m/s", 0.25),
        ],
        outputs: &[output("Share of gas, %", Unit::Number, Against::Nothing)],
        usual_difference: 20.0,
        compute: bubbles,
        broken: |g| {
            let share = bubbles(g)[0];
            doubts(&[(share > 30.0, "So many bubbles join into plugs with a law of their own")])
        },
    },
    Formula {
        id: "settling",
        name: "Grains that settle in a liquid",
        written: "v (1 + 0.15 Re^0.687) = (dp - d) g D^2 / (18 u);  in a crowd v (1 - a)^2.65",
        source: "L. Schiller, A. Naumann (1935); J. F. Richardson, W. N. Zaki (1954)",
        assumes: &["The grains are balls of one size", "The liquid stands still and has no walls near"],
        inputs: &[
            long("size", "Diameter", 0.2),
            value("heavy", "Density of the grains", Unit::Density, 2650.0, Proposed::Usual),
            thick("Density of the liquid", 998.0),
            number("viscosity", "Viscosity, mPa s", 1.0),
            number("crowd", "Share of the grains, %", 0.0).or_zero(),
        ],
        outputs: &[
            output("One alone sinks at", Unit::Velocity, Against::Nothing),
            output("In the crowd", Unit::Velocity, Against::Nothing),
            output("Reynolds number", Unit::Number, Against::Nothing),
        ],
        usual_difference: 10.0,
        compute: settling,
        broken: |g| {
            doubts(&[
                (sinks(g).1 > 800.0, "So fast the drag no longer follows this law"),
                (g.get("crowd") > 40.0, "So close the grains rest on each other"),
            ])
        },
    },
    Formula {
        id: "moving_front",
        name: "Front that boils or melts",
        written: "x = 2 b sqrt(a t);  b exp(b^2) erf(b) = c dT / (sqrt(pi) h)",
        source: "J. Stefan (1891); H. S. Carslaw, J. C. Jaeger, Conduction of Heat in Solids, 11.2",
        assumes: &[
            "The wall is flat and jumps to its temperature at the start",
            "What lies before the front is at the boiling or melting point",
            "Heat only spreads through what is new: nothing flows in it",
        ],
        inputs: &[
            number("hotter", "Wall over the boiling or melting point, K", 10.0),
            number("time", "After, s", 1.0),
            number("conductivity", "Conductivity of what is new, W/(m K)", 0.0248),
            thick("Density of what is new", 0.597),
            number("capacity", "Heat capacity of what is new, J/(kg K)", 2030.0),
            number("latent", "Heat of boiling or melting, kJ/kg", 2257.0),
        ],
        outputs: &[
            output("Thickness of what is new", Unit::Length, Against::Nothing),
            output("Speed of the front then", Unit::Velocity, Against::Nothing),
            output("b", Unit::Number, Against::Nothing),
        ],
        usual_difference: 5.0,
        compute: front,
        broken: |_| Vec::new(),
    },
];
