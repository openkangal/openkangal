// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turbulent flow in a round pipe against the friction chart.
//!
//! Colebrook's formula, which Moody's chart draws, is itself 5 % or so off
//! the measurements it was fitted to. The flow is driven by the fall of
//! pressure the formula gives for a mean speed of 1 m/s; the friction number
//! of the computed flow follows from the speed it reaches.

use crate::flow::{boxed, fluid, mean_speed, reynolds, run, steady};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{hand, Bore, Case, Condition, Fineness, Place, Rod, Turbulence, Wall};

pub fn smooth() -> Problem {
    problem(
        "pipe-turbulent",
        "Turbulent flow in a smooth pipe",
        "A slice of an endless smooth pipe of 1 m bore.",
        (1e5, 0.0),
        |size| solve(size, 1e5, 0.0),
    )
}

pub fn rough() -> Problem {
    problem(
        "pipe-rough",
        "Turbulent flow in a rough pipe",
        "A slice of an endless pipe of 1 m bore whose wall is rough like sand grains of 1 mm.",
        (1e6, 1e-3),
        |size| solve(size, 1e6, 1e-3),
    )
}

fn friction(re: f64, rough: f64) -> f64 {
    hand::pipe_friction(re, rough).unwrap_or(f64::NAN)
}

fn problem(
    id: &'static str,
    title: &'static str,
    about: &'static str,
    (re, rough): (f64, f64),
    solve: fn(f64) -> Result<Run, VerifyError>,
) -> Problem {
    Problem {
        id,
        title,
        physics: Physics::Flow,
        about,
        source: Source::ClosedForm("Colebrook and White"),
        inputs: vec![
            Input::new("bore", 1000.0, "mm"),
            Input::new("sand grains", 1000.0 * rough, "mm"),
            reynolds(re),
        ],
        checks: vec![Check::theory(
            "friction number",
            "",
            friction(re, rough),
            0.06,
        )],
        status: Status::Solved(Method {
            sizes: &[62.5, 31.25],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64, re: f64, rough: f64) -> Result<Run, VerifyError> {
    let h = size / 1000.0;
    let bore = Bore(Rod {
        through: DVec3::new(0.0, 0.013, 0.008),
        along: DVec3::X,
        radius: 0.5,
        face: 1,
    });
    let half = DVec3::new(0.5 * h, 0.625, 0.625);
    let mesh = boxed(
        &bore,
        (-half, half),
        [true, false, false],
        &Fineness::even(h),
    )?;
    let wall = Wall {
        roughness: rough,
        ..Wall::default()
    };
    let mut case = Case::new(fluid(1.0 / re, 1.0)).with(Place::Wall(1), Condition::Wall(wall));
    case.turbulence = Turbulence::Sst;
    let fall = 0.5 * friction(re, rough);
    case.drive = DVec3::X * fall;
    let flow = steady(&mesh, &case)?;
    Ok(run(
        &mesh,
        vec![2.0 * fall / mean_speed(&mesh, &flow).powi(2)],
    ))
}
