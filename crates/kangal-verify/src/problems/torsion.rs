// SPDX-License-Identifier: AGPL-3.0-or-later
//! Torsion of a round bar.
//!
//! One end is held, the other is turned by a prescribed small angle `a`.
//! For a round section the solution `u = a z / L (-y, x, 0)` is exact with
//! both ends held flat (no warping): the torque is `G J a / L` with
//! `J = pi R⁴ / 2`, the shear stress at the surface `G R a / L`. The torque
//! comes from the forces of the support, so this also checks reactions.
//! The displacements are quadratic: what is left is the error of the curved
//! elements at the surface.

use super::with_steel;
use crate::engine::{mesh, set, solve as solve_fe, POISSON, YOUNG};
use crate::geometry::{circle, Part};
use crate::sample::{around_z, mean, moment, near, radius, traction};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_fe::{Material, Restraint};
use std::f64::consts::PI;

const RADIUS: f64 = 10.0;
const LENGTH: f64 = 30.0;
const ANGLE: f64 = 0.002;

pub fn problem() -> Problem {
    let shear = YOUNG / (2.0 * (1.0 + POISSON));
    let twist = ANGLE / LENGTH;
    let torque = shear * PI * RADIUS.powi(4) / 2.0 * twist;
    Problem {
        id: "torsion-round-bar",
        title: "Torsion of a round bar",
        physics: Physics::Static,
        about: "A round bar held at one end, the other end turned about the axis by a prescribed angle.",
        source: Source::ClosedForm("Coulomb's torsion of a circular section"),
        inputs: with_steel(vec![
            Input::new("radius", RADIUS, "mm"),
            Input::new("length", LENGTH, "mm"),
            Input::new("angle", ANGLE, "rad"),
        ]),
        checks: vec![
            Check::exact("torque at the turned end", "N mm", torque, 0.005),
            Check::exact("torque at the held end", "N mm", -torque, 0.005),
            Check::exact("shear stress at the surface", "MPa", shear * RADIUS * twist, 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[5.0, 3.5, 2.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&[circle(0.0, 0.0, RADIUS)], LENGTH)?;
    let mesh = mesh(&part, size)?;
    let mut problem = kangal_fe::Problem::new(Material {
        e: YOUNG,
        nu: POISSON,
    });
    problem.restrain_set(&mesh, &set(part.start()?), [true; 3], 0.0)?;
    let turned = (mesh.node_sets.get(&set(part.end()?)))
        .ok_or(VerifyError::NothingToMeasure("the turned end"))?;
    for &node in turned {
        let [x, y, _] = mesh.nodes[node as usize];
        for (dof, value) in [-ANGLE * y, ANGLE * x, 0.0].into_iter().enumerate() {
            problem.restraints.push(Restraint {
                node,
                dof: dof as u8,
                value,
            });
        }
    }
    let (f, reaction) = solve_fe(&mesh, &problem)?;
    let mut held = reaction.clone();
    let mut driven = reaction;
    for (i, p) in f.nodes.iter().enumerate() {
        if near(p.z, LENGTH) {
            held[i] = glam::DVec3::ZERO;
        } else {
            driven[i] = glam::DVec3::ZERO;
        }
    }
    Ok(f.run(vec![
        moment(&f.nodes, &driven).z,
        moment(&f.nodes, &held).z,
        mean(
            &f,
            "the surface between the ends",
            |p| near(radius(p), RADIUS) && (p.z - LENGTH / 2.0).abs() <= 0.3 * LENGTH,
            |i| traction(&f.stress[i], around_z(f.nodes[i])).z,
        )?,
    ]))
}
