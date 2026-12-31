// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fluids that change and bodies of several matters, against closed forms.

use crate::{
    blocks, solve, Bodies, Body, Bound, Case, Changes, Condition, Entering, Face, Flow, FlowError,
    Fluid, Heat, Mesh, Motion, Options, Other, OverTemperature, Place, Rule, Shape, Shear, Solid,
    Start, Swells, Time, Turbulence, Velocity, Wall, WallHeat, Watch, Zone,
};
use glam::DVec3;
use std::sync::Arc;

const LOW_X: Place = Place::Side(0);
const HIGH_X: Place = Place::Side(1);
const LOW_Y: Place = Place::Side(2);
const HIGH_Y: Place = Place::Side(3);
const SIMPLE: Fluid = Fluid {
    density: 1.0,
    viscosity: 0.01,
    conductivity: 0.01,
    heat_capacity: 1.0,
    expansion: 0.0,
};
/// J/(kg K), and the pressure of the gases here, Pa.
const GAS: f64 = 287.0;
const AROUND: f64 = 1e5;

fn try_run(mesh: &Mesh, case: &Case, options: Options) -> Result<Flow, FlowError> {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let f = solve(mesh, case, &options, &mut watch)?;
    println!(
        "{} rounds, {}: {:?}",
        f.rounds.len(),
        f.converged,
        f.rounds.last()
    );
    Ok(f)
}

fn run(mesh: &Mesh, case: &Case, options: Options) -> Flow {
    try_run(mesh, case, options).unwrap_or_else(|e| panic!("{e}"))
}

fn long() -> Options {
    Options {
        rounds: 6000,
        ..Options::default()
    }
}

fn still() -> Condition {
    Condition::Wall(Wall::default())
}

fn warm(t: f64) -> Condition {
    Condition::Wall(Wall {
        heat: WallHeat::Temperature(t),
        ..Wall::default()
    })
}

fn brings(temperature: f64) -> Entering {
    Entering {
        temperature,
        ..Entering::default()
    }
}

/// A channel one metre high whose flow repeats along x.
fn channel(rows: usize) -> Mesh {
    blocks([2, rows, 1], [true, false, true], |p| {
        DVec3::new(0.1 * p.x, p.y, 0.1 * p.z)
    })
}

/// A row of cells along y, `high` m, its lowest `fluid` cells fluid, the others solid.
fn column(rows: usize, fluid: usize, high: impl Fn(f64) -> f64) -> Mesh {
    let whole = blocks([1, rows, 1], [false; 3], |p| {
        DVec3::new(p.x, high(p.y), p.z)
    });
    let mut mesh = Mesh {
        volume: whole.volume.clone(),
        centre: whole.centre.clone(),
        fluid,
        ..Mesh::default()
    };
    let is_fluid = |c: u32| (c as usize) < fluid;
    for b in &whole.bounds {
        match is_fluid(b.cell) {
            true => mesh.bounds.push(*b),
            false => mesh.solid_bounds.push(*b),
        }
    }
    for f in &whole.faces {
        match (is_fluid(f.from), is_fluid(f.to)) {
            (true, true) => mesh.faces.push(*f),
            (false, false) => mesh.solid_faces.push(*f),
            _ => {
                let side = |cell, area, offset| Bound {
                    cell,
                    place: Place::Wall(1),
                    area,
                    offset,
                };
                (mesh.contacts).push((mesh.bounds.len() as u32, mesh.solid_bounds.len() as u32));
                mesh.bounds.push(side(f.from, f.area, f.start));
                mesh.solid_bounds.push(side(f.to, -f.area, f.end));
            }
        }
    }
    mesh
}

fn mean(f: &Flow) -> f64 {
    f.velocity.iter().map(|u| u.x).sum::<f64>() / f.velocity.len() as f64
}

/// Between two walls 2 H apart the power law gives the mean speed
/// `n / (2 n + 1) H (G H / K)^(1/n)`.
#[test]
fn a_liquid_that_thins_has_the_speed_of_its_law() {
    for (exponent, factor) in [(0.5_f64, 0.02_f64), (1.4, 0.02)] {
        let of = |rows| {
            let mut case = Case::new(SIMPLE).with(LOW_Y, still()).with(HIGH_Y, still());
            // For a mean speed of one.
            let speed = exponent / (2.0 * exponent + 1.0) * 0.5;
            case.drive = DVec3::X * (2.0 * factor * speed.recip().powf(exponent));
            case.changes.shear = Some(Shear::Power {
                yields: 0.0,
                factor,
                exponent,
                most: 1000.0 * factor,
            });
            let f = run(&channel(rows), &case, long());
            assert!(f.converged);
            (mean(&f) - 1.0).abs()
        };
        let (coarse, fine) = (of(20), of(40));
        assert!(fine < 0.01 && fine < coarse, "{exponent}: {coarse} {fine}");
    }
}

/// Between two walls 2 H apart, whether its speed at the inlet or the pressures at both ends
/// are given, it loses `K / H ((2 n + 1) / n U / H)^n` over each metre once the flow has its
/// shape. The liquid is slow, so that it has it at once.
#[test]
fn a_liquid_that_thins_settles_between_openings() {
    let (exponent, factor) = (0.5_f64, 0.02);
    let slope = |speed: f64| {
        factor / 0.5 * ((2.0 * exponent + 1.0) / exponent * speed / 0.5).powf(exponent)
    };
    let mesh = blocks([20, 20, 1], [false, false, true], |p| {
        DVec3::new(3.0 * p.x, p.y, 0.1 * p.z)
    });
    let ends = [
        Condition::Velocity(Velocity::Normal(1.0), brings(0.0)),
        Condition::Pressure(3.0 * slope(1.0), brings(0.0)),
    ];
    for enters in ends {
        let slow = Fluid {
            density: 1e-3,
            viscosity: factor,
            ..SIMPLE
        };
        let mut case = Case::new(slow)
            .with(LOW_Y, still())
            .with(HIGH_Y, still())
            .with(LOW_X, enters)
            .with(HIGH_X, Condition::Pressure(0.0, brings(0.0)));
        case.changes.shear = Some(Shear::Power {
            yields: 0.0,
            factor,
            exponent,
            most: 1000.0 * factor,
        });
        let f = run(&mesh, &case, long());
        assert!(f.converged);
        let at = |x: f64| {
            let near = |c: &usize| (mesh.centre[*c].x - x).abs() < 0.01;
            let own: Vec<f64> = (0..mesh.fluid)
                .filter(near)
                .map(|c| f.pressure[c])
                .collect();
            own.iter().sum::<f64>() / own.len() as f64
        };
        let lost = (at(1.275) - at(1.725)) / 0.45;
        let speed = f.opening(LOW_X).unwrap().volume_flow / 0.1;
        assert!((speed - 1.0).abs() < 0.06, "{speed}");
        assert!((lost / slope(speed) - 1.0).abs() < 0.02, "{lost} {speed}");
    }
}

/// Bingham's body between two walls: `G H² / (3 mu) (1 - 3/2 f + 1/2 f³)` with the part
/// `f` of the channel that moves as one.
#[test]
fn a_paste_moves_as_a_plug() {
    let (pull, thick, part) = (0.2, 0.01, 0.4);
    let mut case = Case::new(SIMPLE).with(LOW_Y, still()).with(HIGH_Y, still());
    case.drive = DVec3::X * pull;
    case.changes.shear = Some(Shear::Power {
        yields: part * pull * 0.5,
        factor: thick,
        exponent: 1.0,
        most: 2000.0 * thick,
    });
    let mesh = channel(50);
    let f = run(&mesh, &case, long());
    assert!(f.converged);
    let exact = pull * 0.25 / (3.0 * thick) * (1.0 - 1.5 * part + 0.5 * f64::powi(part, 3));
    assert!(
        (mean(&f) / exact - 1.0).abs() < 0.02,
        "{} {exact}",
        mean(&f)
    );
    // The plug: from 0.3 to 0.7 of the height.
    let within = |c: &usize| (mesh.centre[*c].y - 0.5).abs() < 0.17;
    let plug = || (0..mesh.fluid).filter(within).map(|c| f.velocity[c].x);
    let (low, high) = (plug().fold(f64::MAX, f64::min), plug().fold(0.0, f64::max));
    assert!(high / low < 1.01, "{low} {high}");
}

/// A fluid sheared between two walls of one temperature is warmer in the middle by
/// `mu U² / (8 k)`.
#[test]
fn friction_warms_a_sheared_fluid() {
    let mesh = channel(20);
    let slides = Condition::Wall(Wall {
        motion: Motion::Sliding(DVec3::X * 2.0),
        heat: WallHeat::Temperature(0.0),
        ..Wall::default()
    });
    let mut case = Case::new(Fluid {
        viscosity: 0.04,
        ..SIMPLE
    })
    .with(LOW_Y, warm(0.0))
    .with(HIGH_Y, slides);
    case.heat = Heat::Carried;
    case.rubs_warm = true;
    let f = run(&mesh, &case, Options::default());
    let scale = 0.04 * 4.0 / (2.0 * 0.01);
    for (c, t) in mesh.centre.iter().zip(&f.temperature) {
        let exact = scale * c.y * (1.0 - c.y);
        assert!((t - exact).abs() < 0.01 * scale, "{}: {t} {exact}", c.y);
    }
    // All the work of the sliding wall leaves as heat.
    let heat: f64 = f.walls.iter().map(|w| w.heat * w.area.length()).sum();
    let work: f64 = (f.walls.iter().filter(|w| w.place == HIGH_Y))
        .map(|w| w.shear.x * 2.0 * w.area.length())
        .sum();
    assert!((heat / work - 1.0).abs() < 0.01, "{heat} {work}");
}

/// Heat through a layer whose conductivity grows with the temperature passes as by the
/// mean of it.
#[test]
fn a_conductivity_over_the_temperature_counts_by_its_mean() {
    let of = |t: f64| Fluid {
        conductivity: 0.02 + 1e-4 * t,
        ..SIMPLE
    };
    let mut case = Case::new(SIMPLE)
        .with(LOW_Y, warm(100.0))
        .with(HIGH_Y, warm(0.0));
    case.heat = Heat::Carried;
    case.changes.warmth = OverTemperature::new([0.0, 100.0], 50, of).map(Arc::new);
    let f = run(&column(10, 10, |y| y), &case, Options::default());
    let own = f.walls.iter().find(|w| w.place == LOW_Y).unwrap();
    assert!((own.heat / 2.5 - 1.0).abs() < 1e-3, "{}", own.heat);
}

/// An ideal gas in K whose heat capacity grows with the temperature.
fn gas() -> (Fluid, Changes) {
    let of = |t: f64| Fluid {
        density: AROUND / (GAS * t),
        viscosity: 1.8e-5,
        conductivity: 0.03,
        heat_capacity: 1000.0 + 0.2 * (t - 300.0),
        expansion: 1.0 / t,
    };
    let changes = Changes {
        warmth: OverTemperature::new([200.0, 2000.0], 180, of).map(Arc::new),
        swells: Swells::Gas,
        ..Changes::default()
    };
    (of(300.0), changes)
}

/// Gas heated on its way through a duct without friction: the heat it takes up is that of
/// its capacity between the temperatures, it swells, and speeding up costs pressure.
#[test]
fn a_gas_heated_on_its_way_swells_and_speeds_up() {
    let mesh = blocks([60, 1, 1], [false; 3], |p| {
        DVec3::new(p.x, 0.1 * p.y, 0.1 * p.z)
    });
    let (fluid, changes) = gas();
    let passes = fluid.density * 2.0;
    // From 300 to 900 K.
    let takes = 1000.0 * 600.0 + 0.1 * 600.0 * 600.0;
    let mut case = Case::new(fluid)
        .with(
            LOW_X,
            Condition::Velocity(Velocity::Normal(2.0), brings(300.0)),
        )
        .with(HIGH_X, Condition::Pressure(0.0, brings(300.0)));
    case.heat = Heat::Carried;
    case.changes = changes;
    case.zones = vec![Zone {
        shape: Shape::Everywhere,
        rule: Rule::Heated(passes * takes),
    }];
    let f = run(&mesh, &case, long());
    assert!(f.converged && f.mass_error.abs() < 1e-6, "{}", f.mass_error);
    let (first, last) = (f.opening(LOW_X).unwrap(), f.opening(HIGH_X).unwrap());
    assert!((last.temperature / 900.0 - 1.0).abs() < 1e-3, "{last:?}");
    assert!((last.volume_flow / -0.06 - 1.0).abs() < 1e-3, "{last:?}");
    let loss = first.pressure - last.pressure;
    assert!((loss / (passes * 4.0) - 1.0).abs() < 0.02, "{loss}");
}

/// Gas that is heated evenly blows out of a tube open at one end with
/// `L q R / (cp p)`, whatever its temperature is by then.
#[test]
fn a_gas_warmed_over_time_blows_out() {
    let mesh = blocks([20, 1, 1], [false; 3], |p| {
        DVec3::new(p.x, 0.1 * p.y, 0.1 * p.z)
    });
    let of = |t: f64| Fluid {
        density: AROUND / (GAS * t),
        viscosity: 1.8e-5,
        conductivity: 0.03,
        heat_capacity: 1005.0,
        expansion: 1.0 / t,
    };
    let mut case = Case::new(of(300.0)).with(HIGH_X, Condition::Pressure(0.0, brings(300.0)));
    case.heat = Heat::Carried;
    case.changes = Changes {
        warmth: OverTemperature::new([200.0, 2000.0], 180, of).map(Arc::new),
        swells: Swells::Gas,
        ..Changes::default()
    };
    let heat = 1e5;
    case.zones = vec![Zone {
        shape: Shape::Everywhere,
        rule: Rule::Heated(heat),
    }];
    let options = Options {
        rounds: 60,
        time: Some(Time {
            step: 0.02,
            steps: 25,
        }),
        start: Some(Start {
            temperature: vec![300.0; 20],
            ..Start::default()
        }),
        ..Options::default()
    };
    let f = run(&mesh, &case, options);
    let speed = -f.opening(HIGH_X).unwrap().volume_flow / 0.01;
    let exact = heat * GAS / (1005.0 * AROUND);
    assert!((speed / exact - 1.0).abs() < 0.01, "{speed} {exact}");
    // d ln T / dt = q R / (cp p)
    let t = 300.0 * (exact * 0.5).exp();
    assert!(
        (f.temperature[0] / t - 1.0).abs() < 0.005,
        "{} {t}",
        f.temperature[0]
    );
}

#[test]
fn a_closed_room_of_warm_gas_has_a_higher_pressure() {
    let (fluid, changes) = gas();
    let mut case = Case::new(fluid)
        .with(LOW_Y, warm(600.0))
        .with(HIGH_Y, warm(600.0));
    case.heat = Heat::Carried;
    case.changes = changes;
    let f = run(&column(6, 6, |y| y), &case, Options::default());
    let pressed = f.pressed.unwrap();
    assert!((pressed / 2.0 - 1.0).abs() < 1e-6, "{pressed}");
}

/// Bodies of two matters over a layer of fluid, with something between them that holds
/// the heat up: the resistances add up.
#[test]
fn heat_passes_layers_of_unlike_bodies() {
    let mesh = column(10, 2, |y| y);
    let solid = |conductivity| Body {
        solid: Solid {
            density: 1.0,
            conductivity,
            heat_capacity: 1.0,
            source: 0.0,
        },
        warms: None,
    };
    let mut case = Case::new(Fluid {
        conductivity: 0.5,
        ..SIMPLE
    })
    .with(LOW_Y, warm(0.0))
    .with(HIGH_Y, warm(1.0));
    case.heat = Heat::Carried;
    let mut between = vec![0.0; 7];
    between[2] = 0.05;
    case.bodies = Some(Bodies {
        all: vec![solid(2.0), solid(10.0)],
        whose: vec![0, 0, 0, 1, 1, 1, 1, 1],
        between,
    });
    let options = Options {
        tolerance: 1e-9,
        ..long()
    };
    let f = run(&mesh, &case, options);
    let flux = 1.0 / (0.2 / 0.5 + 0.3 / 2.0 + 0.05 + 0.5 / 10.0);
    let own = f.walls.iter().find(|w| w.place == LOW_Y).unwrap();
    assert!((-own.heat / flux - 1.0).abs() < 1e-6, "{} {flux}", own.heat);
    // Half a cell away from where the two bodies meet on either side.
    let jump = f.temperature[5] - f.temperature[4];
    let exact = flux * (0.05 / 2.0 + 0.05 + 0.05 / 10.0);
    assert!((jump / exact - 1.0).abs() < 1e-6, "{jump} {exact}");
}

/// A cold liquid suddenly touches a warm body: where they meet the temperature is at
/// once `e_s / (e_s + e_f)` with `e = sqrt(k rho c)`, and goes into both by the error
/// function.
#[test]
fn a_body_warms_a_liquid_by_the_error_function() {
    const LIQUID: Fluid = Fluid {
        density: 1000.0,
        viscosity: 1e-3,
        conductivity: 0.6,
        heat_capacity: 4000.0,
        expansion: 0.0,
    };
    let metal = Solid {
        density: 8000.0,
        conductivity: 15.0,
        heat_capacity: 500.0,
        source: 0.0,
    };
    let high = |y: f64| {
        if y < 0.5 {
            0.02 * y
        } else {
            0.01 + 0.08 * (y - 0.5)
        }
    };
    let mesh = column(160, 80, high);
    let mut case = Case::new(LIQUID);
    case.heat = Heat::Carried;
    case.solid = Some(metal);
    let mut begin = vec![0.0; 80];
    begin.resize(160, 1.0);
    let options = Options {
        time: Some(Time {
            step: 0.05,
            steps: 200,
        }),
        start: Some(Start {
            temperature: begin,
            ..Start::default()
        }),
        ..Options::default()
    };
    let f = run(&mesh, &case, options);
    let effusion = |k: f64, d: f64, c: f64| (k * d * c).sqrt();
    let (s, l) = (effusion(15.0, 8000.0, 500.0), effusion(0.6, 1000.0, 4000.0));
    let meets = s / (s + l);
    let wall = f.walls.iter().find(|w| w.place == Place::Wall(1)).unwrap();
    assert!(
        (wall.temperature / meets - 1.0).abs() < 0.01,
        "{} {meets}",
        wall.temperature
    );
    // As deep as sqrt(a t): erfc(1/2) = 0.4795.
    let deep = 0.01 - (0.6 / 4e6 * 10.0_f64).sqrt();
    let above = (0..80).find(|c| mesh.centre[*c].y > deep).unwrap();
    let (a, b) = (mesh.centre[above - 1].y, mesh.centre[above].y);
    let on = (deep - a) / (b - a);
    let t = f.temperature[above - 1] * (1.0 - on) + f.temperature[above] * on;
    assert!((t / (0.4795 * meets) - 1.0).abs() < 0.015, "{t}");
}

/// Two channels that nothing joins, as one mesh: the places of the second are openings
/// and walls.
fn two_channels() -> Mesh {
    let one = || {
        blocks([20, 10, 1], [false, false, true], |p| {
            DVec3::new(2.0 * p.x, p.y, 0.1 * p.z)
        })
    };
    let (mut out, other) = (one(), one());
    let first = out.fluid as u32;
    out.volume.extend(&other.volume);
    out.centre.extend(&other.centre);
    out.fluid = out.volume.len();
    out.faces.extend(other.faces.iter().map(|f| Face {
        from: f.from + first,
        to: f.to + first,
        ..*f
    }));
    out.bounds.extend(other.bounds.iter().map(|b| Bound {
        cell: b.cell + first,
        place: match b.place {
            Place::Side(k @ 0..=1) => Place::Opening(k.into()),
            Place::Side(k @ 2..=3) => Place::Wall(k.into()),
            other => other,
        },
        ..*b
    }));
    out
}

fn enters() -> Condition {
    let profile = |p: DVec3| DVec3::X * (6.0 * p.y * (1.0 - p.y));
    Condition::Velocity(Velocity::Field(Arc::new(profile)), brings(0.0))
}

#[test]
fn two_fluids_kept_apart_have_each_its_own_loss() {
    let thick = Fluid {
        density: 1000.0,
        viscosity: 1.0,
        ..SIMPLE
    };
    let outlet = || Condition::Pressure(0.0, brings(0.0));
    let mut case = Case::new(SIMPLE)
        .with(LOW_Y, still())
        .with(HIGH_Y, still())
        .with(LOW_X, enters())
        .with(HIGH_X, outlet())
        .with(Place::Opening(0), enters())
        .with(Place::Opening(1), outlet());
    case.others = vec![Other {
        at: vec![Place::Opening(0)],
        fluid: thick,
        changes: Changes::default(),
    }];
    let mesh = two_channels();
    let f = run(&mesh, &case, long());
    assert!(f.converged);
    // 12 mu U L / h²
    for (from, to, exact) in [
        (LOW_X, HIGH_X, 0.24),
        (Place::Opening(0), Place::Opening(1), 24.0),
    ] {
        let loss = f.pressure_loss(from, to).unwrap();
        assert!((loss / exact - 1.0).abs() < 0.02, "{loss} {exact}");
    }
    assert!((f.opening(Place::Opening(0)).unwrap().mass_flow / 100.0 - 1.0).abs() < 1e-2);
    // Both cannot be in one passage.
    case.others.push(Other {
        at: vec![Place::Wall(2)],
        fluid: SIMPLE,
        changes: Changes::default(),
    });
    let twice = try_run(&mesh, &case, Options::default());
    assert!(matches!(twice, Err(FlowError::BadInput(_))), "{twice:?}");
}

/// What would do nothing, or is not known, is refused and not left out in silence.
#[test]
fn what_cannot_be_is_refused() {
    let mesh = channel(4);
    let plain = || Case::new(SIMPLE).with(LOW_Y, still()).with(HIGH_Y, still());
    let (_, changes) = gas();
    let law = Shear::Between {
        rest: 1.0,
        fast: 0.1,
        time: 1.0,
        exponent: 0.5,
    };
    let mut cold = plain();
    cold.changes = changes;
    let mut rubs = plain();
    rubs.rubs_warm = true;
    let mut stirred = plain();
    stirred.changes.shear = Some(law);
    stirred.turbulence = Turbulence::Sst;
    let mut bare = plain();
    bare.heat = Heat::Carried;
    bare.changes.swells = Swells::Gas;
    for case in [cold, rubs, stirred, bare] {
        let found = try_run(&mesh, &case, Options::default());
        assert!(matches!(found, Err(FlowError::BadInput(_))), "{found:?}");
    }
}
