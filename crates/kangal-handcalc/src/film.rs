// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plates that press a film out between them: oil that flows away, and gas that
//! damps a slow swing and springs under a fast one.

use crate::{doubts, output, value, Against, Formula, Given, Proposed, Unit};
use std::f64::consts::PI;

/// mPa·s in MPa·s.
const VISCOUS: f64 = 1e-9;
/// Below this gap the molecules of air of the room notice the walls, mm.
const FINE: f64 = 0.007;

/// Seconds, and the force at the end for the speed it has there.
fn closing(g: &Given) -> Vec<f64> {
    let [oil, r] = [VISCOUS * g.get("viscosity"), g.get("radius")];
    let [from, to, force] = ["from", "to", "force"].map(|id| g.get(id));
    if to >= from {
        return Vec::new();
    }
    let whole = PI * oil * r.powi(4);
    let time = 3.0 * whole / (4.0 * force) * (1.0 / (to * to) - 1.0 / (from * from));
    let last = 2.0 * to.powi(3) * force / (3.0 * whole);
    // The pressure falls off from the middle with the square of the radius.
    vec![time, last, 2.0 * force / (PI * r * r)]
}

fn thick_oil(g: &Given) -> Vec<&'static str> {
    doubts(&[(
        g.get("from") > 0.1 * g.get("radius"),
        "The gap is more than a tenth of the radius: the film is not thin",
    )])
}

/// Half the width over the depth to which the gas gives way.
fn held_in(g: &Given) -> f64 {
    let turns = 2.0 * PI * g.get("frequency");
    let slow = 6.0 * VISCOUS * g.get("viscosity") * turns / g.get("room");
    0.5 * g.get("wide") * slow.sqrt() / g.get("gap")
}

fn gas(g: &Given) -> Vec<f64> {
    let x = held_in(g);
    // tanh(x + i x)
    let [a, b] = match x < 20.0 {
        true => {
            let below = (2.0 * x).cosh() + (2.0 * x).cos();
            [(2.0 * x).sinh() / below, (2.0 * x).sin() / below]
        }
        false => [1.0, 0.0],
    };
    let locked = g.get("room") * g.get("wide") * g.get("long") / g.get("gap");
    let spring = locked * (1.0 - (a + b) / (2.0 * x));
    let push = locked * (a - b) / (2.0 * x);
    // N/mm, and N·s/m.
    let damping = 1e3 * push / (2.0 * PI * g.get("frequency"));
    vec![spring, damping, locked]
}

fn no_strip(g: &Given) -> Vec<&'static str> {
    doubts(&[
        (
            g.get("long") < 5.0 * g.get("wide"),
            "The strip is less than five times as long as wide: the gas leaves at its short ends too, so it holds less",
        ),
        (
            g.get("gap") > 0.1 * g.get("wide"),
            "The gap is more than a tenth of the width: the film is not thin",
        ),
        (
            g.get("gap") < FINE,
            "The gap is so narrow that the molecules of the gas slip along the walls: it damps less",
        ),
    ])
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "closing_plates",
        name: "Oil pressed out between two round plates",
        written: "t = 3 pi mu R^4 / (4 F) (1 / h2^2 - 1 / h1^2);  at the end: v = 2 F h2^3 / (3 pi mu R^4);  pressure in the middle: 2 F / (pi R^2)",
        source: "Reynolds, On the Theory of Lubrication, Phil. Trans. R. Soc. 177, 1886",
        assumes: &[
            "The plates are stiff and stay parallel, and the film fills them to the edge",
            "The force stays the same and the mass of the plate does not count",
        ],
        inputs: &[
            value("force", "Force that closes them", Unit::Force, 100.0, Proposed::Force),
            value("radius", "Radius of the plates", Unit::Length, 20.0, Proposed::Usual),
            value("from", "Gap at first", Unit::Length, 0.1, Proposed::Usual),
            value("to", "Gap at the end", Unit::Length, 0.02, Proposed::Usual),
            value("viscosity", "Viscosity, mPa·s", Unit::Number, 20.0, Proposed::Usual),
        ],
        outputs: &[
            output("Time it takes, s", Unit::Number, Against::Nothing),
            output("Speed at the end", Unit::Velocity, Against::Nothing),
            output("Pressure in the middle", Unit::Stress, Against::Nothing),
        ],
        usual_difference: 10.0,
        compute: closing,
        broken: thick_oil,
    },
    Formula {
        id: "gas_film",
        name: "Gas between a plate that swings and a wall",
        written: "k + i w c = pa B L / h (1 - tanh(u) / u),  u = B / 2 sqrt(12 i mu w / (pa h^2))",
        source: "Reynolds' equation for a gas of one temperature, solved for a small swing of a long strip",
        assumes: &[
            "The swing is small against the gap and the plate stays parallel to the wall",
            "The strip is open along both long edges",
        ],
        inputs: &[
            value("frequency", "It swings with", Unit::Frequency, 1000.0, Proposed::Usual),
            value("wide", "Width of the strip", Unit::Length, 2.0, Proposed::Usual),
            value("long", "Its length", Unit::Length, 50.0, Proposed::Longest),
            value("gap", "Gap", Unit::Length, 0.01, Proposed::Usual),
            value("viscosity", "Viscosity of the gas, mPa·s", Unit::Number, 0.0182, Proposed::Usual),
            value("room", "Pressure of the room", Unit::Stress, 0.1013, Proposed::Usual),
        ],
        outputs: &[
            output("It springs with", Unit::Stiffness, Against::Nothing),
            output("It damps with, N·s/m", Unit::Number, Against::Nothing),
            output("Springs at most with", Unit::Stiffness, Against::Nothing),
        ],
        usual_difference: 10.0,
        compute: gas,
        broken: no_strip,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn near(got: f64, want: f64, within: f64) {
        assert!((got / want - 1.0).abs() < within, "{got} for {want}");
    }

    /// Followed step by step by a script as well: 0.18096 s.
    #[test]
    fn plates_close_in_a_fifth_of_a_second() {
        let f = &FORMULAS[0];
        let mut values = f.usual();
        near(f.solve(&values).unwrap()[0], 0.1809557, 1e-6);
        // It cannot close to a wider gap.
        values[3] = 0.2;
        assert!(f.solve(&values).is_none());
    }

    /// Against strips across the width: a damper when slow, a spring when fast.
    #[test]
    fn gas_damps_a_slow_swing_and_springs_under_a_fast_one() {
        let f = &FORMULAS[1];
        let at = |frequency: f64| {
            let mut values = f.usual();
            values[0] = frequency;
            f.solve(&values).unwrap()
        };
        for (hz, spring, damping) in [
            (1e3, 2.4711, 7.2584),
            (1e4, 190.53, 5.618),
            (1e5, 821.27, 0.31111),
        ] {
            let out = at(hz);
            near(out[0], spring, 1e-3);
            near(out[1], damping, 1e-3);
            assert!(out[0] < out[2]);
        }
        // mu B³ L / h³ in the end.
        near(at(10.0)[1], 7.28, 1e-3);
        assert!(f.doubts(&f.usual()).is_empty());
    }
}
