// SPDX-License-Identifier: AGPL-3.0-or-later
//! A copper rod in a slice of an endless coil: the field `H = N I / h` at its
//! face falls off inwards, and the mean over its section is `μ0 H m` with
//! `m = 2 J1(k a) / (k a J0(k a))`. The rod makes the heat `-ω μ0 π a² h H² Im m`
//! and takes `μ0 N² π a² (1 - Re m) / h` from the inductance.

use crate::alternating::{bessel, over, round, run_of, swinging, times};
use crate::geometry::{circle, polygon, Part};
use crate::magnetic::{MagneticField, COPPER, MU_0};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::electro::{Cut, MagneticGives, MagneticLaw, WallEdge, Way};
use std::f64::consts::{PI, TAU};

const ROD: f64 = 5.0;
const BORE: f64 = 7.0;
const OUTSIDE: f64 = 10.0;
const HEIGHT: f64 = 3.0;
const CURRENT: f64 = 10.0;
const TURNS: f64 = 30.0;
const FREQUENCY: f64 = 1000.0;

pub fn problem() -> Problem {
    let ka = round(ROD, COPPER, FREQUENCY);
    let [zero, one] = bessel(ka);
    let mean = over([2.0 * one[0], 2.0 * one[1]], times(ka, zero));
    let field = TURNS * CURRENT / HEIGHT;
    let section = PI * ROD * ROD;
    let heat = -TAU * FREQUENCY * MU_0 * section * HEIGHT * field * field * mean[1];
    let wall = OUTSIDE - BORE;
    let empty = PI * (BORE * BORE + wall * (4.0 * BORE + wall) / 6.0);
    let inductance = MU_0 * TURNS * TURNS / HEIGHT * (empty - section * (1.0 - mean[0]));
    Problem {
        id: "rod-in-a-coil",
        title: "Copper rod in an alternating coil",
        physics: Physics::Magnetic,
        about: "A rod of 10 mm along the axis of a long coil at 1000 Hz, where the skin is 2.1 mm deep; the slice goes on without end.",
        source: Source::ClosedForm("the field in an endless round rod, by Bessel's functions"),
        inputs: vec![
            Input::new("radius of the rod", ROD, "mm"),
            Input::new("radius of the bore", BORE, "mm"),
            Input::new("outer radius of the coil", OUTSIDE, "mm"),
            Input::new("height", HEIGHT, "mm"),
            Input::new("effective current", CURRENT, "A"),
            Input::new("turns", TURNS, ""),
            Input::new("frequency", FREQUENCY, "Hz"),
            Input::new("resistivity", COPPER, "ohm mm"),
        ],
        checks: vec![
            Check::exact("heat in the rod", "W", heat, 0.03),
            Check::exact("inductance of the coil", "µH", 1e6 * inductance, 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[2.0, 1.3, 0.9],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let rod = Part::extruded(&[circle(0.0, 0.0, ROD)], HEIGHT)?;
    let wall = [
        [BORE, 0.0],
        [OUTSIDE, 0.0],
        [OUTSIDE, HEIGHT],
        [BORE, HEIGHT],
    ];
    let coil = Part::turned(&polygon(&wall), TAU)?;
    let mut c = MagneticField::new([Cut::Not, Cut::Not, Cut::Both], WallEdge::Across);
    c.body(&rod, MagneticLaw::Straight(1.0), Some(COPPER), size);
    c.body(&coil, MagneticLaw::Straight(1.0), Some(COPPER), size);
    let wound = MagneticGives::Coil {
        current: CURRENT,
        turns: TURNS,
        way: Way::Wound,
        filled: 0.6,
    };
    c.give(1, coil.side(1)?, wound);
    let r = swinging(c, FREQUENCY)?;
    let heat = r.of_bodies[0].loss.unwrap_or(0.0);
    Ok(run_of(&r, vec![heat, 1e6 * r.windings[0].inductance]))
}
