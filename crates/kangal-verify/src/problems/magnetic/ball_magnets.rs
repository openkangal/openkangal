// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two balls magnetised evenly along the line through them. Outside itself
//! such a ball has the field of a point with the moment
//! `m = 4/3 π a³ Br / μ0`, so they pull with exactly
//! `F = 3 μ0 m² / (2 π d⁴)`; inside each alone the flux density is `2/3 Br`.

use crate::geometry::{line, Part};
use crate::magnetic::{mean_flux_z, run_of, MagneticField, MU_0};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::{DVec2, DVec3};
use kangal_analysis::electro::{Cut, MagneticGives, MagneticLaw, Magnetized, WallEdge};
use kangal_kernel::profile::Curve2;
use std::f64::consts::{PI, TAU};

const RADIUS: f64 = 5.0;
const APART: f64 = 14.0;
/// T.
const KEPT: f64 = 1.2;

pub fn problem() -> Problem {
    let moment = 4.0 / 3.0 * PI * RADIUS.powi(3) * KEPT * 1e-6 / MU_0;
    // 1 J/mm is 1000 N.
    let force = 1000.0 * 3.0 * MU_0 * moment * moment / (TAU * APART.powi(4));
    Problem {
        id: "ball-magnets",
        title: "Two ball magnets that pull",
        physics: Physics::Magnetic,
        about: "Two balls in open space, magnetised along the line through their middles, with the permeability of empty space; and one of them alone.",
        source: Source::ClosedForm("the field of an evenly magnetised ball"),
        inputs: vec![
            Input::new("radius", RADIUS, "mm"),
            Input::new("distance of the middles", APART, "mm"),
            Input::new("remanence", KEPT, "T"),
        ],
        checks: vec![
            Check::exact("pull on the lower ball", "N", force, 0.05),
            Check::zero("both pulls together", 0.05),
            Check::exact("flux density in one alone", "T", 2.0 / 3.0 * KEPT, 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[2.0, 1.4, 1.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn ball(at: f64) -> Result<Part, VerifyError> {
    let (from, to) = (DVec2::new(0.0, at - RADIUS), DVec2::new(0.0, at + RADIUS));
    let arc = Curve2::Arc {
        center: DVec2::new(0.0, at),
        start: from,
        end: to,
    };
    Part::turned(&[arc, line(to, from)], TAU)
}

fn magnets<'a>(balls: &[&'a Part], size: f64) -> Result<MagneticField<'a>, VerifyError> {
    let mut c = MagneticField::new([Cut::Not; 3], WallEdge::Along);
    for (body, ball) in balls.iter().enumerate() {
        c.body(ball, MagneticLaw::Straight(1.0), None, size);
        let up = MagneticGives::Magnet {
            way: Magnetized::Along(DVec3::Z),
            remanence: Some(KEPT * 1e-6),
        };
        c.give(body, ball.side(0)?, up);
    }
    Ok(c)
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let (low, high) = (ball(0.0)?, ball(APART)?);
    let alone = magnets(&[&low], size)?.field()?;
    let r = magnets(&[&low, &high], size)?.field()?;
    let [a, b] = [0, 1].map(|i| r.of_bodies[i].force);
    let values = vec![
        a.z,
        (a + b).length() / a.length(),
        1e6 * mean_flux_z(&alone, 0),
    ];
    Ok(run_of(&r, values))
}
