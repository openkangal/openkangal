// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two thin round plates in empty space, with the field at their edges.
//! E. R. Love, Quart. J. Mech. Appl. Math. 2 (1949) 428: with `k` the
//! distance over the radius `a` and
//! `f(s) - 1/π ∫ k f(t) / (k² + (s-t)²) dt = 1` over -1..1,
//! the capacitance is `2 ε0 a ∫ f`.

use crate::electric::{insulator, run_of, FieldCase, EPSILON_0};
use crate::geometry::{circle, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::electro::{Cut, Gives, MadeOf};
use std::f64::consts::PI;

const RADIUS: f64 = 10.0;
const DISTANCE: f64 = 5.0;

/// `∫ f` by Simpson's rule, `f` by repeated insertion.
pub(super) fn whole(k: f64) -> f64 {
    const N: usize = 400;
    let at = |i: usize| -1.0 + 2.0 * i as f64 / N as f64;
    let weight = |i: usize| {
        let w = match i {
            0 | N => 1.0,
            i if i % 2 == 1 => 4.0,
            _ => 2.0,
        };
        w * 2.0 / N as f64 / 3.0
    };
    let mut f = vec![1.0f64; N + 1];
    for _ in 0..400 {
        let part = |i: usize| -> f64 {
            let near = |j: usize| weight(j) * f[j] * k / (k * k + (at(i) - at(j)).powi(2));
            (0..=N).map(near).sum()
        };
        f = (0..=N).map(|i| 1.0 + part(i) / PI).collect();
    }
    (0..=N).map(|i| weight(i) * f[i]).sum()
}

pub fn problem() -> Problem {
    let capacitance = 2.0 * EPSILON_0 * RADIUS * whole(DISTANCE / RADIUS);
    Problem {
        id: "disc-capacitor",
        title: "Round plate capacitor with its edges",
        physics: Physics::Electric,
        about: "Two thin discs in open space, half a radius apart: the field at the edges adds more than two thirds to the plain formula.",
        source: Source::ClosedForm("Love's integral equation for two discs (1949)"),
        inputs: vec![
            Input::new("radius", RADIUS, "mm"),
            Input::new("distance", DISTANCE, "mm"),
        ],
        checks: vec![Check::exact(
            "capacitance",
            "pF",
            1e12 * capacitance,
            0.03,
        )],
        status: Status::Solved(Method {
            sizes: &[2.5, 1.7, 1.1],
            judged_from: 1,
            solve,
        }),
    }
}

/// The plates are coatings on a disc of nothing.
fn solve(size: f64) -> Result<Run, VerifyError> {
    let between = Part::extruded(&[circle(0.0, 0.0, RADIUS)], DISTANCE)?;
    let mut c = FieldCase::new([Cut::Not; 3]);
    c.body(&between, MadeOf::Insulator(insulator(1.0)), size);
    c.charge(0, between.start()?, Gives::Voltage(-0.5));
    c.charge(0, between.end()?, Gives::Voltage(0.5));
    let r = c.field()?;
    // The charge for one volt between them, the plates being alike.
    Ok(run_of(&r, vec![1e12 * r.electrodes[1].charge]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Far apart each disc has its own `8 ε0 a`; the pair has half of it.
    #[test]
    fn far_apart_the_plates_are_alone() {
        let far = 2.0 * whole(1000.0);
        assert!((far / 4.0 - 1.0).abs() < 1e-3, "{far}");
        // Kirchhoff's formula for near plates: a check of the equation.
        let k: f64 = 0.1;
        let near = PI / k + (16.0 * PI / k).ln() - 1.0;
        assert!((2.0 * whole(k) / near - 1.0).abs() < 1e-2);
    }
}
