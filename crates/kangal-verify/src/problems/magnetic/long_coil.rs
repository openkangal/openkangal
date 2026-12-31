// SPDX-License-Identifier: AGPL-3.0-or-later
//! A slice of an endless coil of thick wall. The field grows evenly through
//! the wall to `H = N I / h` and is even inside; outside there is none. With
//! the bore `a` and the wall `t`: `L = μ0 N² π / h (a² + t (4a + t) / 6)`.

use crate::geometry::{polygon, Part};
use crate::magnetic::{run_of, MagneticField, COPPER, MU_0};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::electro::{Cut, MagneticGives, MagneticLaw, WallEdge, Way};
use std::f64::consts::{PI, TAU};

const BORE: f64 = 6.0;
const OUTSIDE: f64 = 9.0;
const HEIGHT: f64 = 3.0;
const CURRENT: f64 = 2.0;
const TURNS: f64 = 30.0;
const FILLED: f64 = 0.6;

pub fn problem() -> Problem {
    let wall = OUTSIDE - BORE;
    let shape = BORE * BORE + wall * (4.0 * BORE + wall) / 6.0;
    let inductance = MU_0 * TURNS * TURNS * PI / HEIGHT * shape;
    // The wire goes round at the middle of the wall.
    let length = PI * (BORE + OUTSIDE);
    let resistance = COPPER * TURNS * TURNS * length / (wall * HEIGHT * FILLED);
    Problem {
        id: "long-coil",
        title: "Slice of a long coil",
        physics: Physics::Magnetic,
        about: "A ring wound evenly, between two flat ends of the room on which the field stands: the coil goes on without end.",
        source: Source::ClosedForm("the law of Ampere around the wall of an endless coil"),
        inputs: vec![
            Input::new("radius of the bore", BORE, "mm"),
            Input::new("outer radius", OUTSIDE, "mm"),
            Input::new("height", HEIGHT, "mm"),
            Input::new("current", CURRENT, "A"),
            Input::new("turns", TURNS, ""),
            Input::new("part of metal", FILLED, ""),
        ],
        checks: vec![
            Check::exact("inductance", "µH", 1e6 * inductance, 0.02),
            Check::exact("energy", "µJ", 1e6 * 0.5 * inductance * CURRENT * CURRENT, 0.02),
            Check::exact("resistance", "mohm", 1e3 * resistance, 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[2.0, 1.2, 0.8],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let wall = [
        [BORE, 0.0],
        [OUTSIDE, 0.0],
        [OUTSIDE, HEIGHT],
        [BORE, HEIGHT],
    ];
    let coil = Part::turned(&polygon(&wall), TAU)?;
    let mut c = MagneticField::new([Cut::Not, Cut::Not, Cut::Both], WallEdge::Across);
    c.body(&coil, MagneticLaw::Straight(1.0), Some(COPPER), size);
    let wound = MagneticGives::Coil {
        current: CURRENT,
        turns: TURNS,
        way: Way::Wound,
        filled: FILLED,
    };
    c.give(0, coil.side(1)?, wound);
    let r = c.field()?;
    let resistance = r.windings[0].resistance.unwrap_or(0.0);
    let values = vec![1e6 * r.inductance[0][0], 1e6 * r.energy, 1e3 * resistance];
    Ok(run_of(&r, values))
}
