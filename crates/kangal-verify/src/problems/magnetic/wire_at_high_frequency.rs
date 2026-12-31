// SPDX-License-Identifier: AGPL-3.0-or-later
//! A slice of a long round wire whose alternating current keeps to its skin:
//! `Z = k ρ h J0(k a) / (2 π a J1(k a))` with `k = (1 - j) / δ`.

use crate::alternating::{bessel, over, round, run_of, swinging, times};
use crate::geometry::{circle, Part};
use crate::magnetic::{MagneticField, COPPER};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::electro::{Cut, MagneticGives, MagneticLaw, WallEdge};
use std::f64::consts::PI;

const WIRE: f64 = 2.0;
const LENGTH: f64 = 2.0;
const CURRENT: f64 = 100.0;
const FREQUENCY: f64 = 10_000.0;

pub fn problem() -> Problem {
    let ka = round(WIRE, COPPER, FREQUENCY);
    let [zero, one] = bessel(ka);
    // Over the resistance with steady current.
    let ratio = 0.5 * times(ka, over(zero, one))[0];
    let steady = COPPER * LENGTH / (PI * WIRE * WIRE);
    Problem {
        id: "wire-at-high-frequency",
        title: "Skin of a wire",
        physics: Physics::Magnetic,
        about: "A slice of a copper wire of 4 mm in open space at 10 kHz, where the current keeps to a skin of 0.66 mm.",
        source: Source::ClosedForm("the field in an endless round wire, by Bessel's functions"),
        inputs: vec![
            Input::new("radius of the wire", WIRE, "mm"),
            Input::new("length", LENGTH, "mm"),
            Input::new("effective current", CURRENT, "A"),
            Input::new("frequency", FREQUENCY, "Hz"),
            Input::new("resistivity", COPPER, "ohm mm"),
        ],
        checks: vec![
            Check::exact("resistance over the steady one", "", ratio, 0.02),
            Check::exact("heat", "mW", 1e3 * CURRENT * CURRENT * steady * ratio, 0.03),
        ],
        status: Status::Solved(Method {
            sizes: &[1.0, 0.6, 0.4],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let wire = Part::extruded(&[circle(0.0, 0.0, WIRE)], LENGTH)?;
    let mut c = MagneticField::new([Cut::Not, Cut::Not, Cut::Both], WallEdge::Along);
    c.body(&wire, MagneticLaw::Straight(1.0), Some(COPPER), size);
    c.give(0, wire.start()?, MagneticGives::In(CURRENT));
    c.give(0, wire.end()?, MagneticGives::Out);
    let r = swinging(c, FREQUENCY)?;
    let own = &r.windings[0];
    let ratio = own.resistance.unwrap_or(0.0) / own.steady.unwrap_or(f64::INFINITY);
    Ok(run_of(&r, vec![ratio, 1e3 * r.loss()]))
}
