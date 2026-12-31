// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thick curved beam in pure bending (Golovin's solution).
//!
//! A quarter of a ring between the radii `a` and `b`, both flat sides on
//! sliders (plane strain, `E' = E / (1 - nu²)`). In pure bending of a ring
//! piece the sections stay flat: with
//!
//! `s_r = A / r² + B (1 + 2 ln r) + 2 C`, `s_t = -A / r² + B (3 + 2 ln r) + 2 C`
//!
//! the displacement along the angle `t` is `4 B r t / E'`. So holding the
//! end `t = 0` with a slider and moving the end `t = pi/2` by `w r` along the
//! angle, free along the radius, is this solution exactly, with
//! `B = w E' / (2 pi)`. `A` and `C` follow from `s_r = 0` at both radii:
//!
//! `A (1/a² - 1/b²) = 2 B ln(b/a)`, `2 C = -A / a² - B (1 + 2 ln a)`.
//!
//! The moment is the integral of `r s_t` over the section,
//! `[-A ln r + B r² (1 + ln r) + C r²]` from `a` to `b`; a unit test holds it
//! against numerical integration.

use super::with_steel;
use crate::engine::{mesh, set, solve as solve_fe, POISSON, YOUNG};
use crate::geometry::{ring_sector, Part};
use crate::sample::{hoop, mean, moment, near, radius};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_fe::{Material, Restraint};
use std::f64::consts::{FRAC_PI_2, PI};

const INNER: f64 = 20.0;
const OUTER: f64 = 40.0;
const THICKNESS: f64 = 6.0;
/// By how much the end turns, rad.
const TURN: f64 = 1e-3;

/// The constants of the stress field.
pub(super) struct Golovin {
    a: f64,
    b: f64,
    c: f64,
}

impl Golovin {
    pub(super) fn new() -> Golovin {
        let plane = YOUNG / (1.0 - POISSON * POISSON);
        let b = TURN * plane / (2.0 * PI);
        let a = 2.0 * b * (OUTER / INNER).ln() / (INNER.powi(-2) - OUTER.powi(-2));
        let c = -0.5 * (a / INNER.powi(2) + b * (1.0 + 2.0 * INNER.ln()));
        Golovin { a, b, c }
    }

    /// Zero at both radii: what the tests hold the constants against.
    #[cfg(test)]
    pub(super) fn radial(&self, r: f64) -> f64 {
        self.a / (r * r) + self.b * (1.0 + 2.0 * r.ln()) + 2.0 * self.c
    }

    pub(super) fn hoop(&self, r: f64) -> f64 {
        -self.a / (r * r) + self.b * (3.0 + 2.0 * r.ln()) + 2.0 * self.c
    }

    /// The integral of `r s_t` over the section, for one mm of thickness.
    pub(super) fn moment(&self) -> f64 {
        let whole = |r: f64| -self.a * r.ln() + self.b * r * r * (1.0 + r.ln()) + self.c * r * r;
        whole(OUTER) - whole(INNER)
    }
}

pub fn problem() -> Problem {
    let g = Golovin::new();
    Problem {
        id: "curved-beam-bending",
        title: "Thick curved beam in pure bending",
        physics: Physics::Static,
        about: "A quarter of a thick ring between sliders on its flat sides; one end on a slider, the other turned about the centre by a prescribed angle and free along the radius.",
        source: Source::ClosedForm("Golovin's solution for a curved bar (plane strain)"),
        inputs: with_steel(vec![
            Input::new("inner radius", INNER, "mm"),
            Input::new("outer radius", OUTER, "mm"),
            Input::new("thickness", THICKNESS, "mm"),
            Input::new("turn of the end", TURN, "rad"),
        ]),
        checks: vec![
            Check::exact("moment at the turned end", "N mm", g.moment() * THICKNESS, 0.005),
            Check::exact("hoop stress inside", "MPa", g.hoop(INNER), 0.04),
            Check::exact("hoop stress outside", "MPa", g.hoop(OUTER), 0.04),
        ],
        status: Status::Solved(Method {
            sizes: &[5.0, 3.5, 2.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&ring_sector(INNER, OUTER, 0.0, FRAC_PI_2), THICKNESS)?;
    let mesh = mesh(&part, size)?;
    let mut problem = kangal_fe::Problem::new(Material {
        e: YOUNG,
        nu: POISSON,
    });
    for side in [part.start()?, part.end()?] {
        problem.restrain_set(&mesh, &set(side), [false, false, true], 0.0)?;
    }
    problem.restrain_set(&mesh, &set(part.side(0)?), [false, true, false], 0.0)?;
    let turned = (mesh.node_sets.get(&set(part.side(2)?)))
        .ok_or(VerifyError::NothingToMeasure("the turned end"))?;
    // At t = pi/2 the angle rises along -x and the radius is y.
    for &node in turned {
        problem.restraints.push(Restraint {
            node,
            dof: 0,
            value: -TURN * mesh.nodes[node as usize][1],
        });
    }
    let (f, reaction) = solve_fe(&mesh, &problem)?;
    let driven: Vec<DVec3> = (f.nodes.iter().zip(&reaction))
        .map(|(p, r)| if near(p.x, 0.0) { *r } else { DVec3::ZERO })
        .collect();
    let hoop_at = |place, at: f64| {
        mean(
            &f,
            place,
            |p| near(radius(p), at),
            |i| hoop(&f.stress[i], f.nodes[i]),
        )
    };
    Ok(f.run(vec![
        moment(&f.nodes, &driven).z,
        hoop_at("the inner radius", INNER)?,
        hoop_at("the outer radius", OUTER)?,
    ]))
}
