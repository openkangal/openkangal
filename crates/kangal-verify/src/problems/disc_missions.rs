// SPDX-License-Identifier: AGPL-3.0-or-later
//! Start, one hot hour and stop of a thin solid disc, again and again.
//!
//! At the centre both stresses in the plane are `s = (3 + nu) / 8 rho w² R²`
//! and so is the von Mises stress. Fatigue: every mission is a cycle from 0
//! to s, after Goodman `1 / n = s / 2 / S + s / 2 / Rm` with the endurance
//! limit S. Creep: by Larson and Miller the hours to rupture are
//! `10^(P(s) / T - C)`; Robinson's sum breaks the disc after as many missions
//! of one hour.

use super::with_steel;
use crate::engine::{Case, DENSITY, POISSON};
use crate::geometry::{line, ring_sector, Part};
use crate::sample::mean;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::{DVec2, DVec3};
use kangal_analysis::fatigue::creep::{
    compute_mission, Interaction, LarsonMiller, Mission, Origin, RuptureStress, Stage, Temperature,
};
use kangal_analysis::fatigue::{
    compute, stress_fields, FatigueCase, Loading, Measure, SnCurve, Strength, StressLife,
};
use std::f64::consts::FRAC_PI_2;

const RADIUS: f64 = 100.0;
const THICKNESS: f64 = 4.0;
const SPEED: f64 = 3000.0;
const LIMIT: f64 = 250.0;
const TENSILE: f64 = 900.0;
const TEMPERATURE: f64 = 900.0;
const CONSTANT: f64 = 20.0;

/// The creep parameter of a stress, K.
fn parameter(stress: f64) -> f64 {
    1000.0 * (32.0 - 4.0 * stress.log10())
}

pub fn problem() -> Problem {
    let stress = (3.0 + POISSON) / 8.0 * DENSITY * (SPEED * RADIUS).powi(2);
    let half = 0.5 * stress;
    Problem {
        id: "disc-missions",
        title: "Missions of a hot spinning disc",
        physics: Physics::Fatigue,
        about: "A thin free disc that starts, runs hot for an hour and stops; a quarter of it.",
        source: Source::ClosedForm(
            "rotating disc in plane stress, Goodman's line, Larson and Miller's parameter",
        ),
        inputs: with_steel(vec![
            Input::new("radius", RADIUS, "mm"),
            Input::new("thickness", THICKNESS, "mm"),
            Input::new("speed", SPEED, "rad/s"),
            Input::new("density", DENSITY, "t/mm³"),
            Input::new("temperature", TEMPERATURE, "K"),
            Input::new("endurance limit", LIMIT, "MPa"),
            Input::new("tensile strength", TENSILE, "MPa"),
            Input::new("creep parameter at 100 MPa", parameter(100.0), "K"),
            Input::new("creep parameter at 1000 MPa", parameter(1000.0), "K"),
            Input::new("constant of the creep parameter", CONSTANT, ""),
        ]),
        checks: vec![
            Check::theory(
                "safety of starts and stops at the centre",
                "",
                1.0 / (half / LIMIT + half / TENSILE),
                0.02,
            ),
            // The life goes with the power 4.4 of the stress.
            Check::theory(
                "missions to creep rupture at the centre",
                "",
                10f64.powf(parameter(stress) / TEMPERATURE - CONSTANT),
                0.05,
            ),
        ],
        status: Status::Solved(Method {
            sizes: &[12.0, 8.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    // Curve 1 of a sector is its outer arc.
    let arc = ring_sector(RADIUS / 2.0, RADIUS, 0.0, FRAC_PI_2).swap_remove(1);
    let profile = [
        line(DVec2::ZERO, DVec2::new(RADIUS, 0.0)),
        arc,
        line(DVec2::new(0.0, RADIUS), DVec2::ZERO),
    ];
    let part = Part::extruded(&profile, THICKNESS)?;
    let (r, f) = Case::new(&part, size)
        .slide(&[part.side(0)?, part.side(2)?, part.start()?])
        .spin(DVec3::ZERO, DVec3::Z, SPEED)
        .solve()?;
    let fields = stress_fields(&[&r])?;
    let curve = SnCurve::slope(LIMIT, 1e6, 10.0, Some(-1.0))?;
    let strength = Strength::Stress(StressLife::new(curve, Some(TENSILE), None));
    let mut starts = FatigueCase::new(fields[0], Loading::ZeroToMax, strength);
    starts.wanted = 1e7;
    let starts = compute(&starts, &mut |_| true)?;
    let missions = compute_mission(&mission(fields), &mut |_| true)?;
    let centre = |p: DVec3| p.truncate().length() < 1e-6;
    Ok(f.run(vec![
        mean(&f, "the axis", centre, |i| starts.safety[i])?,
        mean(&f, "the axis", centre, |i| missions.life[i])?,
    ]))
}

/// Creep alone.
fn mission(fields: Vec<&[[f64; 6]]>) -> Mission<'_> {
    Mission {
        fields,
        stages: vec![Stage {
            factors: vec![1.0],
            temperature: Temperature::Even(TEMPERATURE),
            hours: 1.0,
        }],
        stops: true,
        rupture: LarsonMiller {
            constant: CONSTANT,
            points: [1.0, 100.0, 1000.0].map(|s| [s, parameter(s)]).into(),
            temperatures: [800.0, 1000.0],
            scatter: 0.0,
            origin: Origin::default(),
        },
        rupture_stress: RuptureStress::default(),
        creep: None,
        fatigue: None,
        measure: Measure::SignedVonMises,
        interaction: Interaction::Sum,
        wanted: 1000.0,
    }
}
