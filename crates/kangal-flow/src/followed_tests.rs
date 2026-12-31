// SPDX-License-Identifier: AGPL-3.0-or-later
//! Large eddies followed in time: what enters, what is refused, and the turbulent channel.

use crate::{
    blocks, solve, solve_march, ByError, Case, Condition, Entering, Flow, FlowError, Fluid,
    Followed, Heat, March, Marched, Mesh, Options, Place, Time, Turbulence, TurbulentFields,
    Velocity, Wall, Watch,
};
use glam::DVec3;
use std::f64::consts::PI;

fn fluid(viscosity: f64) -> Fluid {
    Fluid {
        density: 1.0,
        viscosity,
        conductivity: 1.0,
        heat_capacity: 1.0,
        expansion: 0.0,
    }
}

fn marched(
    mesh: &Mesh,
    case: &Case,
    options: &Options,
    march: &March,
) -> Result<Marched, FlowError> {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    solve_march(mesh, case, options, &mut watch, march, &mut |_, _| {})
}

/// A duct without friction at its sides into which air enters at 1 m/s.
fn duct() -> (Mesh, Case) {
    let mesh = blocks([20, 10, 10], [false; 3], |p| {
        DVec3::new(2.0 * p.x, p.y, p.z)
    });
    let stirred = Entering {
        turbulence: 0.1,
        ..Entering::default()
    };
    let mut case = Case::new(fluid(1e-4))
        .with(
            Place::Side(0),
            Condition::Velocity(Velocity::Normal(1.0), stirred),
        )
        .with(
            Place::Side(1),
            Condition::Pressure(0.0, Entering::default()),
        );
    case.turbulence = Turbulence::Followed(Followed {
        enters: Some(0.3),
        ..Followed::USUAL
    });
    (mesh, case)
}

fn steps(step: f64, steps: usize) -> Options {
    Options {
        rounds: 20,
        tolerance: 1e-5,
        time: Some(Time { step, steps }),
        ..Options::default()
    }
}

/// As much enters as without eddies, and beside the inlet the flow swings by what was asked:
/// 1.5 times the square of 0.1 m/s.
#[test]
fn eddies_enter_with_the_flow() {
    let (mesh, case) = duct();
    let march = March {
        means_from: Some(1.0),
        ..March::default()
    };
    let ran = marched(&mesh, &case, &steps(0.02, 400), &march).unwrap();
    let enters = ran.flow.opening(Place::Side(0)).unwrap().volume_flow;
    assert!((enters - 1.0).abs() < 1e-9, "{enters}");
    assert_eq!(ran.flow.unseen.len(), mesh.fluid);
    assert!(ran.flow.turbulence.is_none());
    let means = ran.means.unwrap();
    let first = (mesh.centre.iter().zip(&means.stir)).filter(|(c, _)| c.x < 0.1);
    let (sum, count) = first.fold((0.0, 0.0), |(s, n), (_, k)| (s + k, n + 1.0));
    let mean = sum / count;
    println!("swings by {mean:.5} m2/s2 beside the inlet");
    assert!((0.004..0.03).contains(&mean), "{mean}");
}

#[test]
fn what_is_not_followed_is_refused() {
    let (mesh, case) = duct();
    let refused = |case: &Case, options: &Options, march: &March| {
        matches!(
            marched(&mesh, case, options, march),
            Err(FlowError::BadInput(_))
        )
    };
    let (options, plain) = (steps(0.02, 1), March::default());
    assert!(!refused(&case, &options, &plain));
    let found = March {
        by_error: Some(ByError {
            tolerance: 1e-3,
            crossed: 1.0,
        }),
        ..March::default()
    };
    assert!(refused(&case, &options, &found));
    let mut warm = case.clone();
    warm.heat = Heat::Carried;
    assert!(refused(&warm, &options, &plain));
    let mut bent = case.clone();
    bent.corrections.bends = true;
    assert!(refused(&bent, &options, &plain));
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let steady = solve(&mesh, &case, &Options::default(), &mut watch);
    assert!(matches!(steady, Err(FlowError::BadInput(_))));
}

/// Friction velocity times half the height over the viscosity.
const UNITS: f64 = 392.24;
/// R. D. Moser, J. Kim, N. N. Mansour, Direct numerical simulation of turbulent channel flow up
/// to Re_tau = 590, Physics of Fluids 11 (1999): distance from the wall, mean speed, and energy
/// of the swings where the three are given.
const MEANS: [(f64, f64); 7] = [
    (9.5307, 8.1754),
    (29.858, 13.479),
    (50.958, 14.902),
    (98.400, 16.493),
    (198.91, 18.535),
    (301.61, 19.758),
    (392.24, 20.133),
];
const SWINGS: [(f64, f64); 3] = [(29.858, 4.0033), (98.400, 2.5524), (198.91, 1.6519)];

/// The mean speed over the height, and speed and energy of the swings by distance from a wall.
fn channel(count: [usize; 3], step: f64, runs: f64) -> (f64, Vec<[f64; 3]>) {
    const GROWS: f64 = 2.2;
    let mesh = blocks(count, [true, false, true], |p| {
        let y = 1.0 + (GROWS * (2.0 * p.y - 1.0)).tanh() / GROWS.tanh();
        DVec3::new(2.0 * PI * p.x, y, PI * p.z)
    });
    let away = |c: &DVec3| UNITS * c.y.min(2.0 - c.y);
    let law = |y: f64| y.min(2.44 * y.max(1.0).ln() + 5.2);
    let averaged = Flow {
        velocity: (mesh.centre.iter())
            .map(|c| DVec3::X * law(away(c)))
            .collect(),
        pressure: vec![0.0; mesh.fluid],
        turbulence: Some(TurbulentFields {
            k: (mesh.centre.iter())
                .map(|c| 2.5 * (0.1 * away(c)).min(1.0))
                .collect(),
            ..TurbulentFields::default()
        }),
        ..Flow::default()
    };
    let wall = || Condition::Wall(Wall::default());
    let mut case = Case::new(fluid(1.0 / UNITS))
        .with(Place::Side(2), wall())
        .with(Place::Side(3), wall());
    case.drive = DVec3::X;
    case.turbulence = Turbulence::Followed(Followed::USUAL);
    let options = Options {
        start: Some(averaged.stirred_up(&mesh, 0.3, 1)),
        ..steps(step, (runs / step) as usize)
    };
    let march = March {
        means_from: Some(runs / 3.0),
        ..March::default()
    };
    let means = marched(&mesh, &case, &options, &march)
        .unwrap()
        .means
        .unwrap();
    let mut rows = vec![[0.0; 3]; count[1].div_ceil(2)];
    let in_a_row = (2 * count[0] * count[2]) as f64;
    for (i, c) in mesh.centre.iter().enumerate() {
        let row = i / count[0] % count[1];
        let own = &mut rows[row.min(count[1] - 1 - row)];
        own[0] = away(c);
        own[1] += means.flow.velocity[i].x / in_a_row;
        own[2] += means.stir[i] / in_a_row;
    }
    let speeds = means.flow.velocity.iter().zip(&mesh.volume);
    let through: f64 = speeds.map(|(u, v)| u.x * v).sum();
    (through / mesh.volume.iter().sum::<f64>(), rows)
}

fn at(rows: &[[f64; 3]], y: f64, which: usize) -> f64 {
    let next = rows.partition_point(|r| r[0] < y);
    if next == 0 || next == rows.len() {
        return rows[next.min(rows.len() - 1)][which];
    }
    let (a, b) = (rows[next - 1], rows[next]);
    a[which] + (b[which] - a[which]) * (y - a[0]) / (b[0] - a[0])
}

/// The force is given, so the speed must come out: 17.545 over the height. Friction alone would
/// tell nothing, for two errors may cancel in it: so the swings are held as well.
fn held(count: [usize; 3], step: f64, [speed, places, swings]: [f64; 3]) {
    let (mean, rows) = channel(count, step, 30.0);
    println!("mean speed {mean:.3}, wanted 17.545");
    for (y, u) in MEANS {
        println!("y+ {y:7.2}: speed {:.3}, wanted {u}", at(&rows, y, 1));
    }
    for (y, k) in SWINGS {
        println!("y+ {y:7.2}: swings {:.3}, wanted {k}", at(&rows, y, 2));
    }
    assert!((mean / 17.545 - 1.0).abs() < speed, "{mean}");
    let fits = |known: &[(f64, f64)], which, within: f64| {
        (known.iter()).all(|(y, v)| (at(&rows, *y, which) / v - 1.0).abs() < within)
    };
    assert!(fits(&MEANS, 1, places) && fits(&SWINGS, 2, swings));
}

/// Cells of 39 by 19.5 wall units: a first look.
#[test]
#[ignore = "hours in any build"]
fn a_channel_of_large_cells_has_its_speed() {
    held([64, 64, 64], 1.5e-3, [0.06, 0.08, 0.3]);
}

/// Cells of 20 by 10 wall units.
#[test]
#[ignore = "days in any build"]
fn a_channel_has_its_speed_and_its_swings() {
    held([124, 96, 124], 7.6e-4, [0.03, 0.04, 0.15]);
}
