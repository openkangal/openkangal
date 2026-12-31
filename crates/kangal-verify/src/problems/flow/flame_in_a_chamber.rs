// SPDX-License-Identifier: AGPL-3.0-or-later
//! A burner for natural gas in a round chamber with cooled walls: a jet of gas in a ring
//! of air, 0.5 m wide and 1.7 m long.
//!
//! Garréton and Simonin gave the case to a workshop of 1994 with temperatures measured
//! in the chamber. The conditions are those told by C. V. da Silva and others (COBEM
//! 2013, Ribeirão Preto), the measured temperatures are read from figure 5 of C. V. da
//! Silva, H. A. Vielmo and F. H. R. França, "Numerical simulation of the combustion of
//! methane and air in a cylindrical chamber", to about 20 K. Their own computation is up
//! to 170 K above the measured ones at 1.312 m and 500 K at 0.912 m. How the outlet
//! looks is not written there; it is taken as a hole of the width they name, 0.25 m.

use crate::flow::{compute, run, HIGH_X, HIGH_Y, LOW_X};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_burn::{Fuel, Steps};
use kangal_flow::{
    blocks, Burning, Case, Condition, Entering, Flow, Fluid, Mesh, Options, Place, Turbulence,
    Velocity, Wall, WallHeat,
};

const LENGTH: f64 = 1.7;
const RADIUS: f64 = 0.25;
/// Of the tube of gas, and of the ring of air around it.
const GAS: f64 = 0.03;
const AIR: f64 = 0.05;
const OUT: f64 = 0.125;
/// The cells begin this near to the axis.
const NEAREST: f64 = 1e-3;
/// Half the angle of the wedge that is computed for the whole circle, rad.
const HALF: f64 = 0.05;
/// Of the walls, K.
const COOLED: f64 = 393.15;

const GAS_ENTERS: Place = Place::Opening(1);
const AIR_ENTERS: Place = Place::Opening(2);
const LEAVES: Place = Place::Opening(3);
const ENDS: Place = Place::Wall(1);

/// Along the axis, away from it, m, and what was measured there, K.
const MEASURED: [(f64, f64, f64); 3] = [
    (0.312, 0.197, 1144.0),
    (1.312, 0.110, 1600.0),
    (1.312, 0.194, 1511.0),
];

pub fn problem() -> Problem {
    let at = |i: usize, name| Check::theory(name, "K", MEASURED[i].2, 0.15);
    Problem {
        id: "flame-in-a-chamber",
        title: "Gas flame in a cooled chamber",
        physics: Physics::Flow,
        about: "A jet of natural gas in a ring of air burns in a round chamber of 0.5 m by 1.7 m, 600 kW.",
        source: Source::Benchmark("Garréton & Simonin 1994"),
        inputs: vec![
            Input::new("gas", 0.01453, "kg/s"),
            Input::new("air", 0.1988, "kg/s"),
            Input::new("temperature of the walls", COOLED, "K"),
        ],
        checks: vec![
            at(0, "temperature beside the jet, 0.312 m behind the burner"),
            at(1, "temperature at half the radius, 1.312 m behind it"),
            at(2, "temperature near the wall, 1.312 m behind it"),
        ],
        status: Status::Solved(Method {
            sizes: &[10.0, 6.67, 5.0],
            judged_from: 2,
            solve,
        }),
    }
}

fn from_axis(p: DVec3) -> f64 {
    p.y.hypot(p.z)
}

/// A wedge, with twice the size of the cells along the axis.
fn chamber(size: f64) -> Mesh {
    let count = |length: f64| (length / size).round() as usize;
    let mut mesh = blocks([count(0.5 * LENGTH), count(RADIUS), 1], [false; 3], |p| {
        let (r, angle) = (NEAREST + (RADIUS - NEAREST) * p.y, HALF * (2.0 * p.z - 1.0));
        DVec3::new(LENGTH * p.x, r * angle.cos(), r * angle.sin())
    });
    for i in 0..mesh.bounds.len() {
        let b = &mut mesh.bounds[i];
        let away = from_axis(mesh.centre[b.cell as usize]);
        b.place = match b.place {
            LOW_X if away < GAS => GAS_ENTERS,
            LOW_X if away < AIR => AIR_ENTERS,
            HIGH_X if away < OUT => LEAVES,
            LOW_X | HIGH_X => ENDS,
            other => other,
        };
    }
    mesh
}

/// What enters evenly: kg/s through the whole circle, m², the part that is gas, K. The
/// fluctuations have the strength and the length of the source.
fn entering(
    flow: f64,
    area: f64,
    stream: f64,
    temperature: f64,
    molar: f64,
    [strength, length, viscosity]: [f64; 3],
) -> Condition {
    let density = 101_325.0 * molar / (kangal_burn::R * temperature);
    let speed = flow / (density * area);
    // Eddies of the length `l` have the viscosity 0.09^(1/4) k^(1/2) l.
    let k = 1.5 * (strength * speed).powi(2);
    let eddies = 0.09f64.powf(0.25) * k.sqrt() * length;
    Condition::Velocity(
        Velocity::Normal(speed),
        Entering {
            temperature,
            substance: stream,
            turbulence: strength,
            viscosity_ratio: eddies * density / viscosity,
            ..Entering::default()
        },
    )
}

fn case() -> Case {
    // By amount 90 % of methane and 10 % of nitrogen.
    let molar = 0.9 * Fuel::Methane.gas().mass() + 0.1 * kangal_burn::Gas::Nitrogen.mass();
    let cooled = Condition::Wall(Wall {
        heat: WallHeat::Temperature(COOLED),
        ..Wall::default()
    });
    let circle = |r: f64| std::f64::consts::PI * r * r;
    let ring = circle(AIR) - circle(GAS);
    let gas = entering(
        0.01453,
        circle(GAS),
        1.0,
        313.15,
        molar,
        [0.1, 0.03, 1.2e-5],
    );
    let air = entering(0.1988, ring, 0.0, 323.15, 0.02885, [0.06, 0.04, 1.95e-5]);
    let back = Entering {
        temperature: 1500.0,
        ..Entering::default()
    };
    let mut case = Case::new(Fluid::AIR)
        .with(GAS_ENTERS, gas)
        .with(AIR_ENTERS, air)
        .with(LEAVES, Condition::Pressure(0.0, back))
        .with(ENDS, cooled.clone())
        .with(HIGH_Y, cooled);
    case.turbulence = Turbulence::Sst;
    case.burning = Some(Burning {
        idle: 0.1 * kangal_burn::Gas::Nitrogen.mass() / molar,
        // 23 % by mass, with a little steam.
        oxygen: 0.207,
        steps: Some(Steps::Two),
        shine: Some(0.6),
        ..Burning::new(Fuel::Methane)
    });
    case
}

/// The temperature of the cell nearest to a place.
fn near(mesh: &Mesh, flow: &Flow, along: f64, away: f64) -> f64 {
    let off = |c: &DVec3| (c.x - along).hypot(from_axis(*c) - away);
    (mesh.centre.iter().zip(&flow.temperature))
        .min_by(|a, b| off(a.0).total_cmp(&off(b.0)))
        .map_or(f64::NAN, |c| *c.1)
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let mesh = chamber(size / 1000.0);
    let options = Options {
        rounds: 10_000,
        tolerance: 1e-4,
        ..Options::default()
    };
    let flow = compute(&mesh, &case(), &options)?;
    if !flow.converged {
        return Err(VerifyError::NothingToMeasure("a steady flame"));
    }
    let at = MEASURED.map(|(along, away, _)| near(&mesh, &flow, along, away));
    Ok(run(&mesh, at.to_vec()))
}
