// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solver on meshes of its own, against closed forms. The published
//! benchmarks are in `kangal-verify`.

use crate::{
    blocks, solve, Case, Condition, Entering, Flow, Fluid, Heat, Mesh, Motion, Options, Place,
    Velocity, Wall, WallHeat, Watch, Watched,
};
use glam::DVec3;

const LOW_Y: Place = Place::Side(2);
const HIGH_Y: Place = Place::Side(3);
/// Reynolds and Prandtl numbers can be read from the viscosity.
const SIMPLE: Fluid = Fluid {
    density: 1.0,
    viscosity: 0.01,
    conductivity: 0.01,
    heat_capacity: 1.0,
    expansion: 0.0,
};

fn run(mesh: &Mesh, case: &Case, options: Options) -> Flow {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |r| {
            if r.round % 50 == 0 {
                println!("{r:?}");
            }
        },
    };
    let t = std::time::Instant::now();
    let f = solve(mesh, case, &options, &mut watch).unwrap_or_else(|e| panic!("{e}"));
    println!(
        "{} cells, {} rounds, converged {}, {:.2?}: {:?}",
        mesh.cells(),
        f.rounds.len(),
        f.converged,
        t.elapsed(),
        f.rounds.last()
    );
    f
}

fn still() -> Condition {
    Condition::Wall(Wall::default())
}

/// A channel one metre high between two walls; the flow repeats along x.
fn driven_channel(rows: usize) -> Flow {
    let mesh = blocks([2, rows, 1], [true, false, true], |p| {
        DVec3::new(0.2 * p.x, p.y, 0.1 * p.z)
    });
    let mut case = Case::new(SIMPLE).with(LOW_Y, still()).with(HIGH_Y, still());
    case.drive = DVec3::X * 0.12;
    run(&mesh, &case, Options::default())
}

#[test]
fn a_driven_channel_has_its_parabola() {
    // Mean velocity G h² / (12 mu) = 1.
    let error = |rows| {
        let f = driven_channel(rows);
        assert!(f.converged);
        let mean = f.velocity.iter().map(|u| u.x).sum::<f64>() / f.velocity.len() as f64;
        let shear: f64 = f.walls.iter().map(|w| w.shear.x * w.area.length()).sum();
        // The walls hold what drives the flow: 0.12 N/m³ in 0.02 m³.
        assert!((shear / 0.0024 - 1.0).abs() < 1e-3, "{shear}");
        (mean - 1.0).abs()
    };
    let (coarse, fine) = (error(10), error(20));
    assert!(fine < 3.2e-3 && coarse / fine > 3.5, "{coarse} {fine}");
}

/// A flow that creeps to its end and may stop by the force on a wall: that force against
/// the run that goes on.
#[test]
fn a_flow_that_may_end_early_ends_where_it_would_go() {
    let mesh = blocks([2, 40, 1], [true, false, true], |p| {
        DVec3::new(0.2 * p.x, p.y, 0.1 * p.z)
    });
    let mut case = Case::new(SIMPLE).with(LOW_Y, still()).with(HIGH_Y, still());
    case.drive = DVec3::X * 0.12;
    for relax in [0.8, 0.05] {
        let options = |still| Options {
            rounds: 6000,
            tolerance: 1e-9,
            relax,
            watched: vec![Watched::Force {
                walls: vec![LOW_Y],
                along: DVec3::X,
            }],
            still,
            ..Options::default()
        };
        let early = run(&mesh, &case, options(Some(1e-4)));
        let long = run(&mesh, &case, options(None));
        let force = |f: &Flow| f.rounds.last().unwrap().watched[0];
        let off = force(&early) / force(&long) - 1.0;
        println!(
            "{relax}: {} rounds of {}, off by {off:.1e}",
            early.rounds.len(),
            long.rounds.len()
        );
        assert!(off.abs() < 3e-4, "{relax}: {off}");
    }
}

/// Channel with an inlet of the finished profile and a free outlet.
#[test]
fn a_channel_with_ends_loses_pressure_evenly() {
    let mesh = blocks([40, 20, 1], [false, false, true], |p| {
        DVec3::new(4.0 * p.x, p.y, 0.1 * p.z)
    });
    let profile = |p: DVec3| DVec3::X * (6.0 * p.y * (1.0 - p.y));
    let case = Case::new(SIMPLE)
        .with(LOW_Y, still())
        .with(HIGH_Y, still())
        .with(
            Place::Side(0),
            Condition::Velocity(
                Velocity::Field(std::sync::Arc::new(profile)),
                Entering::default(),
            ),
        )
        .with(
            Place::Side(1),
            Condition::Pressure(0.0, Entering::default()),
        );
    let f = run(&mesh, &case, Options::default());
    assert!(f.converged && f.mass_error.abs() < 1e-9, "{}", f.mass_error);
    // 12 mu U L / h²
    let loss = f.pressure_loss(Place::Side(0), Place::Side(1)).unwrap();
    assert!((loss / 0.48 - 1.0).abs() < 0.01, "{loss}");
    // The result does not depend on how the rounds were held back.
    let slow = Options {
        relax: 0.6,
        tolerance: 1e-6,
        ..Options::default()
    };
    let g = run(&mesh, &case, slow);
    let other = g.pressure_loss(Place::Side(0), Place::Side(1)).unwrap();
    assert!((loss / other - 1.0).abs() < 1e-3, "{loss} {other}");
    // Nor on a simple scheme at the start, nor on where it may end.
    let careful = Options {
        relax: 0.5,
        careful: true,
        ..Options::default()
    };
    let g = run(&mesh, &case, careful);
    let other = g.pressure_loss(Place::Side(0), Place::Side(1)).unwrap();
    assert!(
        g.converged && (loss / other - 1.0).abs() < 1e-4,
        "{loss} {other}"
    );
    let known = Options {
        tolerance: 0.0,
        within: Some(1e-3),
        watched: vec![Watched::PressureLoss(Place::Side(0), Place::Side(1))],
        ..Options::default()
    };
    let g = run(&mesh, &case, known);
    let other = g.pressure_loss(Place::Side(0), Place::Side(1)).unwrap();
    assert!(g.rounds.len() < 1500 && (loss / other - 1.0).abs() < 1e-3);
}

/// Between turning cylinders, on a mesh of rings: bent cells, and a wall that
/// turns shears the fluid by its turning too.
#[test]
fn a_turning_shaft_drags_the_fluid_round() {
    let ring = |p: DVec3| {
        let (r, a) = (1.0 + p.x, std::f64::consts::TAU * p.y);
        DVec3::new(r * a.cos(), r * a.sin(), 0.1 * p.z)
    };
    let turning = Wall {
        motion: Motion::Turning(crate::Axis {
            through: DVec3::ZERO,
            rate: DVec3::Z,
        }),
        ..Wall::default()
    };
    let case = Case::new(SIMPLE)
        .with(Place::Side(0), Condition::Wall(turning))
        .with(Place::Side(1), still());
    // Torque per length 4 pi mu w R1² R2² / (R2² - R1²).
    let exact = -4.0 * std::f64::consts::PI * 0.01 * 4.0 / 3.0 * 0.1;
    let error = |rows: usize| {
        let mesh = blocks([rows, 4 * rows, 1], [false, true, true], ring);
        let f = run(&mesh, &case, Options::default());
        let torque = f.force(|p| p == Place::Side(0), DVec3::ZERO).moment.z;
        (torque / exact - 1.0).abs()
    };
    let (coarse, fine) = (error(10), error(20));
    println!("{coarse} {fine}");
    assert!(coarse / fine > 3.0 && fine < 0.01, "{coarse} {fine}");
}

/// Warm fluid through an insulated channel that began colder: in the end all is as warm as what
/// enters, no heat is on its way, and the computation knows that it is done.
#[test]
fn heat_settles_where_all_becomes_equally_warm() {
    let mesh = blocks([20, 8, 1], [false, false, true], |p| {
        DVec3::new(2.0 * p.x, p.y, 0.1 * p.z)
    });
    let warm = |temperature| Entering {
        temperature,
        ..Entering::default()
    };
    let mut case = Case::new(SIMPLE)
        .with(LOW_Y, still())
        .with(HIGH_Y, still())
        .with(
            Place::Side(0),
            Condition::Velocity(Velocity::Normal(1.0), warm(100.0)),
        )
        .with(Place::Side(1), Condition::Pressure(0.0, warm(20.0)));
    case.heat = Heat::Carried;
    let f = run(&mesh, &case, Options::default());
    assert!(f.converged, "{:?}", f.rounds.last());
    assert!(f.temperature.iter().all(|t| (t - 100.0).abs() < 1e-3));
    // Nor is a rounding of nothing a loss.
    let quality = f.quality(&mesh.volume, case.turbulence);
    assert!(quality.heat_error.abs() < 1e-3, "{quality:?}");
}

/// Two layers, fluid at rest and carried heat: with walls at given
/// temperatures the heat passes evenly, and what enters leaves.
#[test]
fn heat_passes_through_a_channel() {
    let mesh = blocks([2, 20, 1], [true, false, true], |p| {
        DVec3::new(0.2 * p.x, p.y, 0.1 * p.z)
    });
    let warm = |t| {
        Condition::Wall(Wall {
            heat: WallHeat::Temperature(t),
            ..Wall::default()
        })
    };
    let mut case = Case::new(SIMPLE)
        .with(LOW_Y, warm(10.0))
        .with(HIGH_Y, warm(50.0));
    case.drive = DVec3::X * 0.12;
    case.heat = Heat::Carried;
    let f = run(&mesh, &case, Options::default());
    for w in &f.walls {
        let q = if w.place == HIGH_Y { 0.4 } else { -0.4 };
        assert!((w.heat / q - 1.0).abs() < 1e-3, "{}", w.heat);
    }
    assert!(f.heat_error.abs() < 1e-5);
}

/// Kovasznay's flow behind a row of rods, an exact solution of the equations
/// with friction, pressure and motion all at work, on bent cells: the errors
/// must fall with the square of the size of the cells.
#[test]
fn an_exact_flow_is_met_to_second_order() {
    use std::f64::consts::PI;
    let re = 40.0;
    let fluid = Fluid {
        viscosity: 1.0 / re,
        ..SIMPLE
    };
    let decay = 0.5 * re - (0.25 * re * re + 4.0 * PI * PI).sqrt();
    let velocity = move |p: DVec3| {
        let (e, a) = ((decay * p.x).exp(), 2.0 * PI * p.y);
        DVec3::new(1.0 - e * a.cos(), decay / (2.0 * PI) * e * a.sin(), 0.0)
    };
    let pressure = |p: DVec3| -0.5 * (2.0 * decay * p.x).exp();
    let errors = |n: usize| {
        let mesh = blocks([n, n, 1], [false, false, true], |p| {
            let bend = 0.03 * (2.0 * PI * p.x).sin() * (2.0 * PI * p.y).sin();
            DVec3::new(1.5 * (p.x + bend) - 0.5, p.y + bend - 0.5, 0.1 * p.z)
        });
        let known = || {
            Condition::Velocity(
                Velocity::Field(std::sync::Arc::new(velocity)),
                Entering::default(),
            )
        };
        let case = (0..4).fold(Case::new(fluid), |c, s| c.with(Place::Side(s), known()));
        let options = Options {
            tolerance: 1e-7,
            ..Options::default()
        };
        let f = run(&mesh, &case, options);
        let whole: f64 = mesh.volume.iter().sum();
        let mean = |of: &dyn Fn(usize) -> f64| -> f64 {
            (0..mesh.cells())
                .map(|i| of(i) * mesh.volume[i])
                .sum::<f64>()
                / whole
        };
        let level = mean(&|i| f.pressure[i] - pressure(mesh.centre[i]));
        let u = mean(&|i| (f.velocity[i] - velocity(mesh.centre[i])).length_squared());
        let p = mean(&|i| (f.pressure[i] - pressure(mesh.centre[i]) - level).powi(2));
        (u.sqrt(), p.sqrt())
    };
    let (coarse, fine) = (errors(16), errors(32));
    let order = |a: f64, b: f64| (a / b).log2();
    let (u, p) = (order(coarse.0, fine.0), order(coarse.1, fine.1));
    println!("errors {coarse:?} {fine:?}, orders {u:.2} {p:.2}");
    assert!(u > 1.8 && p > 1.5 && fine.0 < 5e-3, "{u} {p}");
}

/// Taylor and Green's eddies die away by friction as `exp(-2 nu k² t)`: second
/// order in the step of time.
#[test]
fn eddies_die_away_in_time() {
    use std::f64::consts::TAU;
    let n = 32;
    let mesh = blocks([n, n, 1], [true, true, true], |p| {
        DVec3::new(TAU * p.x, TAU * p.y, 0.1 * p.z)
    });
    let fluid = Fluid {
        viscosity: 0.1,
        ..SIMPLE
    };
    let start = crate::Start {
        velocity: (mesh.centre.iter())
            .map(|c| DVec3::new(c.x.sin() * c.y.cos(), -c.x.cos() * c.y.sin(), 0.0))
            .collect(),
        pressure: (mesh.centre.iter())
            .map(|c| 0.25 * ((2.0 * c.x).cos() + (2.0 * c.y).cos()))
            .collect(),
        ..crate::Start::default()
    };
    let left = |steps: usize| {
        let options = Options {
            rounds: 30,
            tolerance: 1e-7,
            time: Some(crate::Time {
                step: 2.0 / steps as f64,
                steps,
            }),
            start: Some(start.clone()),
            ..Options::default()
        };
        let f = run(&mesh, &Case::new(fluid), options);
        let size = |u: &[DVec3]| u.iter().map(|u| u.length_squared()).sum::<f64>().sqrt();
        size(&f.velocity) / size(&start.velocity)
    };
    let values = [left(40), left(20), left(10)];
    println!("{values:?}, exact {}", (-0.4f64).exp());
    // Steps alone: the difference falls four times with half the step.
    let ratio = (values[2] - values[1]) / (values[1] - values[0]);
    assert!((2.8..6.0).contains(&ratio), "{ratio}");
    assert!(
        (values[0] / (-0.4f64).exp() - 1.0).abs() < 0.005,
        "{values:?}"
    );
}

/// Oil through a bore with two branches: round walls cut by the cells, corners,
/// openings on two sides, eddies in the blind end.
#[test]
fn a_flow_through_bores_that_meet_settles() {
    let fine = crate::Fineness::even(1e-3);
    let mesh = crate::build(
        &crate::samples::Bores,
        &crate::samples::Bores::room(),
        &fine,
        &|| false,
    )
    .unwrap()
    .mesh;
    let oil = Fluid {
        density: 870.0,
        viscosity: 0.05,
        ..Fluid::WATER
    };
    let flow = 1e-4;
    let enters = Condition::VolumeFlow(flow, Entering::default());
    let leaves = || Condition::Pressure(0.0, Entering::default());
    let case = Case::new(oil)
        .with(Place::Opening(0), enters)
        .with(Place::Opening(1), leaves())
        .with(Place::Opening(2), leaves());
    let f = run(&mesh, &case, Options::default());
    assert!(f.converged && f.mass_error.abs() < 1e-9);
    let out = |i| -f.opening(Place::Opening(i)).unwrap().volume_flow / flow;
    assert!((out(1) + out(2) - 1.0).abs() < 1e-9);
    // Between the branches friction takes 128 mu l Q / (pi d⁴) = 46 Pa, while
    // the stream that slows from 0.5 to 0.25 m/s gains 81 Pa: the far branch gets
    // a little more.
    assert!(out(2) > out(1) && out(2) < 0.55, "{} {}", out(1), out(2));
}

/// Oil that hardly conducts, between warm walls: all heat is carried. No oil may
/// be colder than what enters nor warmer than the walls, and what the walls give
/// has to leave.
#[test]
fn heat_never_runs_from_cold_to_warm() {
    let bores = crate::samples::Bores;
    let fine = crate::Fineness::even(1.25e-3);
    let built = crate::build(&bores, &crate::samples::Bores::room(), &fine, &|| false);
    let mesh = built.unwrap().mesh;
    let oil = Fluid {
        density: 870.0,
        viscosity: 0.05,
        ..Fluid::WATER
    };
    let cool = Entering {
        temperature: 20.0,
        ..Entering::default()
    };
    let leaves = || Condition::Pressure(0.0, cool);
    let mut case = Case::new(oil)
        .with(Place::Opening(0), Condition::VolumeFlow(1e-4, cool))
        .with(Place::Opening(1), leaves())
        .with(Place::Opening(2), leaves());
    for face in 1..=3 {
        let warm = Wall {
            heat: WallHeat::Temperature(80.0),
            ..Wall::default()
        };
        case = case.with(Place::Wall(face), Condition::Wall(warm));
    }
    case.heat = Heat::Carried;
    let f = run(&mesh, &case, Options::default());
    // Over the heat that passes: no more than the rounds were asked for.
    let lost = f.quality(&mesh.volume, case.turbulence).heat_error;
    println!("heat {} W, {lost:.1e} of what passes", f.heat_error);
    assert!(f.converged && lost < Options::default().tolerance, "{lost}");
    let all = || f.temperature.iter().copied();
    let (low, high) = (all().fold(f64::MAX, f64::min), all().fold(0.0, f64::max));
    assert!(low > 20.0 - 1e-3 && high < 80.0 + 1e-3, "{low} {high}");
}

/// A hot block with bores that no heat leaves but through the fluid takes the temperature of
/// that fluid within some tens of rounds, also where the flow feels the heat and is held back,
/// and nowhere is any piece of wall colder than what enters or hotter than the block was.
#[test]
fn metal_reaches_its_temperature_soon() {
    let fine = crate::Fineness {
        solid: true,
        ..crate::Fineness::even(2.5e-3)
    };
    let room = crate::samples::Bores::room();
    let built = crate::build(&crate::samples::Bores, &room, &fine, &|| false);
    let mesh = built.unwrap().mesh;
    let cool = Entering {
        temperature: 20.0,
        ..Entering::default()
    };
    let leaves = || Condition::Pressure(0.0, cool);
    let mut case = Case::new(Fluid::AIR)
        .with(Place::Opening(0), Condition::VolumeFlow(1e-4, cool))
        .with(Place::Opening(1), leaves())
        .with(Place::Opening(2), leaves());
    case.solid = Some(crate::Solid {
        density: 7850.0,
        conductivity: 45.0,
        heat_capacity: 480.0,
        source: 0.0,
    });
    let hot = crate::Start {
        temperature: vec![300.0; mesh.cells()],
        ..crate::Start::default()
    };
    let gravity = DVec3::NEG_Z * 9.81;
    for heat in [Heat::Carried, Heat::Rising { gravity, at: 20.0 }] {
        case.heat = heat;
        let options = Options {
            rounds: 80,
            start: Some(hot.clone()),
            ..Options::default()
        };
        let f = run(&mesh, &case, options);
        let warmest = f.temperature[mesh.fluid..]
            .iter()
            .fold(0.0, |a: f64, b| a.max(*b));
        println!("warmest {warmest}");
        assert!(warmest < 25.0, "{warmest}");
        for w in f.walls.iter().filter(|w| matches!(w.place, Place::Wall(_))) {
            assert!(
                w.temperature > 20.0 - 1e-3 && w.temperature < 300.0,
                "{w:?}"
            );
        }
    }
}

/// One cell at the sharp end of the bore has its centre behind its own walls,
/// and an eddy draws fluid back in through an outlet. Neither keeps the flow from
/// settling.
#[test]
fn a_turbulent_flow_in_bores_settles() {
    let bores = crate::samples::Bores;
    let fine = crate::Fineness::even(1.7e-3);
    let built = crate::build(&bores, &crate::samples::Bores::room(), &fine, &|| false);
    let mesh = built.unwrap().mesh;
    let free = Entering::default();
    let mut case = Case::new(Fluid::WATER)
        .with(Place::Opening(0), Condition::VolumeFlow(1e-4, free))
        .with(Place::Opening(1), Condition::Pressure(0.0, free))
        .with(Place::Opening(2), Condition::Pressure(0.0, free));
    case.turbulence = crate::Turbulence::Sst;
    let options = Options {
        rounds: 300,
        ..Options::default()
    };
    let f = run(&mesh, &case, options);
    let fastest = f.velocity.iter().map(|u| u.length()).fold(0.0, f64::max);
    // The mean speed in the narrow bores is 0.64 m/s.
    assert!(fastest < 2.0, "{fastest}");
    let left = f.quality(&mesh.volume, case.turbulence).momentum;
    assert!(left < 0.02, "{left}");
}
