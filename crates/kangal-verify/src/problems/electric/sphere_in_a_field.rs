// SPDX-License-Identifier: AGPL-3.0-or-later
//! An insulating sphere in a field that is even far from it. Plates and
//! mirror walls around one sphere make it one of a cubic lattice, whose
//! permittivity is known: Lord Rayleigh, Phil. Mag. 34 (1892) 481, with the
//! factor of the second term corrected by I. Runge (1925):
//! `ε = 1 + 3 f / (1/β - f - 1.306 γ f^(10/3))`, `β = (k-1)/(k+2)`,
//! `γ = (k-1)/(k+4/3)`, `f` the part of the space the spheres fill.
//!
//! The walls are those of the lattice, so nothing is cut off. What is missing
//! is the shape: straight edges between places on the sphere enclose less than
//! it, by about `3 h²/(8 R²)` of its volume for edges of length `h`, and the
//! gain follows the volume. It comes out 8.9, 4.7 and 2.6 % low at the three
//! sizes; only the finest is judged.

use crate::electric::{insulator, run_of, FieldCase, EPSILON_0};
use crate::geometry::{line, polygon, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec2;
use kangal_analysis::electro::{Cut, Gives, MadeOf};
use kangal_kernel::profile::Curve2;
use std::f64::consts::{PI, TAU};

const RADIUS: f64 = 6.0;
const GAP: f64 = 20.0;
const PLATE: f64 = 1.0;
const FILLED: f64 = 4.0;

/// The capacitance with the sphere over that without it.
fn gain() -> f64 {
    let f = 4.0 / 3.0 * PI * (RADIUS / GAP).powi(3);
    let (beta, gamma) = (
        (FILLED - 1.0) / (FILLED + 2.0),
        (FILLED - 1.0) / (FILLED + 4.0 / 3.0),
    );
    1.0 + 3.0 * f / (1.0 / beta - f - 1.306 * gamma * f.powf(10.0 / 3.0))
}

pub fn problem() -> Problem {
    Problem {
        id: "sphere-in-a-field",
        title: "Insulating sphere in an even field",
        physics: Physics::Electric,
        about: "A sphere in the middle of a cube between two plates; the other sides are mirrors.",
        source: Source::ClosedForm("Rayleigh's permittivity of a cubic lattice of spheres"),
        inputs: vec![
            Input::new("radius", RADIUS, "mm"),
            Input::new("side of the cube", GAP, "mm"),
            Input::new("relative permittivity", FILLED, ""),
        ],
        checks: vec![Check::exact(
            "capacitance gained by the sphere",
            "%",
            100.0 * (gain() - 1.0),
            0.04,
        )],
        status: Status::Solved(Method {
            sizes: &[3.5, 2.5, 1.7],
            judged_from: 2,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let half = 0.5 * GAP;
    let square = polygon(&[[-half, -half], [half, -half], [half, half], [-half, half]]);
    let low = Part::slab(&square, -PLATE, 0.0)?;
    let high = Part::slab(&square, GAP, GAP + PLATE)?;
    let (from, to) = (
        DVec2::new(0.0, half - RADIUS),
        DVec2::new(0.0, half + RADIUS),
    );
    let arc = Curve2::Arc {
        center: DVec2::new(0.0, half),
        start: from,
        end: to,
    };
    let ball = Part::turned(&[arc, line(to, from)], TAU)?;
    let mut c = FieldCase::new([Cut::Both; 3]);
    c.body(&low, MadeOf::Conductor, 1.5 * size);
    c.body(&high, MadeOf::Conductor, 1.5 * size);
    c.body(&ball, MadeOf::Insulator(insulator(FILLED)), size);
    c.charge(0, low.end()?, Gives::Voltage(0.0));
    c.charge(1, high.start()?, Gives::Voltage(1.0));
    let r = c.field()?;
    let empty = EPSILON_0 * GAP;
    Ok(run_of(&r, vec![100.0 * (r.between(0, 1) / empty - 1.0)]))
}
