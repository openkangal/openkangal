// SPDX-License-Identifier: AGPL-3.0-or-later
//! Each rule of a zone against its closed form.

use crate::{
    blocks, solve, Axis, Case, Condition, Entering, FanCurve, Flow, Fluid, Heat, Mesh, Motion,
    Options, Place, Rule, Shape, Velocity, Wall, Watch, Zone,
};
use glam::{DMat3, DVec3};

const FLUID: Fluid = Fluid {
    density: 2.0,
    viscosity: 0.01,
    conductivity: 0.02,
    heat_capacity: 5.0,
    expansion: 0.0,
};
const IN: Place = Place::Side(0);
const OUT: Place = Place::Side(1);

fn run(mesh: &Mesh, case: &Case) -> Flow {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let options = Options {
        tolerance: 1e-7,
        ..Options::default()
    };
    let f = solve(mesh, case, &options, &mut watch).unwrap();
    println!("{} rounds, {:?}", f.rounds.len(), f.rounds.last());
    assert!(f.converged);
    f
}

/// A duct of 2 x 0.5 x 0.5 without friction at its sides.
fn duct() -> Mesh {
    blocks([20, 5, 5], [false; 3], |p| {
        DVec3::new(2.0 * p.x, 0.5 * p.y, 0.5 * p.z)
    })
}

fn slab(from: f64, to: f64) -> Shape {
    Shape::Box {
        low: DVec3::new(from, -1.0, -1.0),
        high: DVec3::new(to, 1.0, 1.0),
    }
}

/// A filter whose sides do not lie on the lines of the cells.
#[test]
fn a_filter_holds_the_flow_back() {
    let mut case = Case::new(FLUID)
        .with(
            IN,
            Condition::Velocity(Velocity::Normal(3.0), Entering::default()),
        )
        .with(OUT, Condition::Pressure(0.0, Entering::default()));
    case.zones = vec![Zone {
        shape: slab(0.93, 1.18),
        rule: Rule::Porous {
            viscous: DVec3::new(2000.0, 1e4, 1e4),
            inertial: DVec3::new(4.0, 40.0, 40.0),
        },
    }];
    let f = run(&duct(), &case);
    let exact = (0.01 * 2000.0 * 3.0 + 0.5 * 2.0 * 4.0 * 9.0) * 0.25;
    let loss = f.pressure_loss(IN, OUT).unwrap();
    assert!((loss / exact - 1.0).abs() < 1e-3, "{loss} {exact}");
}

/// The same as a body of any form, told by how deep a place lies in it.
#[test]
fn a_filter_of_any_form() {
    let mut case = Case::new(FLUID)
        .with(
            IN,
            Condition::Velocity(Velocity::Normal(3.0), Entering::default()),
        )
        .with(OUT, Condition::Pressure(0.0, Entering::default()));
    let depth = |p: DVec3| (p.x - 0.93).min(1.18 - p.x);
    case.zones = vec![Zone {
        shape: Shape::Body(crate::ByPlace(std::sync::Arc::new(depth))),
        rule: Rule::Porous {
            viscous: DVec3::splat(2000.0),
            inertial: DVec3::splat(4.0),
        },
    }];
    let f = run(&duct(), &case);
    let exact = (0.01 * 2000.0 * 3.0 + 0.5 * 2.0 * 4.0 * 9.0) * 0.25;
    let loss = f.pressure_loss(IN, OUT).unwrap();
    // A flat side is cut off exactly wherever it lies in a cell.
    assert!((loss / exact - 1.0).abs() < 0.02, "{loss} {exact}");
}

/// A fan in a duct open at both ends: its rise becomes motion.
#[test]
fn a_fan_blows_from_still_air() {
    let mut case = Case::new(FLUID)
        .with(IN, Condition::OpenAir(0.0, Entering::default()))
        .with(OUT, Condition::OpenAir(0.0, Entering::default()));
    case.zones = vec![Zone {
        shape: Shape::Cylinder {
            from: DVec3::new(0.97, 0.25, 0.25),
            to: DVec3::new(1.12, 0.25, 0.25),
            radius: 1.0,
        },
        rule: Rule::Fan {
            direction: DVec3::X,
            rise: 16.0,
            thickness: 0.15,
        },
    }];
    let f = run(&duct(), &case);
    let flow = f.opening(IN).unwrap().volume_flow;
    // rise = density / 2 v², 0.25 m²
    assert!((flow - 1.0).abs() < 0.01, "{flow}");
    assert!(f.opening(OUT).unwrap().volume_flow < 0.0);
}

/// Heat made in a slab of the duct warms what passes.
#[test]
fn a_heater_warms_the_flow() {
    let cold = Entering {
        temperature: 15.0,
        ..Entering::default()
    };
    let mut case = Case::new(FLUID)
        .with(IN, Condition::VolumeFlow(0.25, cold))
        .with(OUT, Condition::Pressure(0.0, cold));
    case.heat = Heat::Carried;
    case.zones = vec![Zone {
        shape: slab(0.5, 0.75),
        rule: Rule::Heated(400.0),
    }];
    let f = run(&duct(), &case);
    // 400 W/m³ in 0.0625 m³ over 2 · 5 · 0.25 W/K.
    let out = f.opening(OUT).unwrap().temperature;
    assert!((out - 25.0).abs() < 1e-3, "{out}");
}

/// Between two cylinders of which the inner one turns, seen from outside and
/// from a frame that turns with it: the same flow.
#[test]
fn a_turning_frame_changes_nothing() {
    let ring = |p: DVec3| {
        let (r, a) = (1.0 + p.x, std::f64::consts::TAU * p.y);
        DVec3::new(r * a.cos(), r * a.sin(), 0.1 * p.z)
    };
    let mesh = blocks([24, 96, 1], [false, true, true], ring);
    let axis = Axis {
        through: DVec3::ZERO,
        rate: DVec3::Z * 0.5,
    };
    let shaft = Wall {
        motion: Motion::Turning(axis),
        ..Wall::default()
    };
    let mut case = Case::new(FLUID)
        .with(IN, Condition::Wall(shaft))
        .with(OUT, Condition::Wall(Wall::default()));
    let still = run(&mesh, &case);
    case.zones = vec![Zone {
        shape: Shape::Everywhere,
        rule: Rule::Turning(axis),
    }];
    let turning = run(&mesh, &case);
    let torque = |f: &Flow| f.force(|p| p == IN, DVec3::ZERO).moment.z;
    let (a, b) = (torque(&still), torque(&turning));
    let exact = -4.0 * std::f64::consts::PI * 0.01 * 0.5 * 4.0 / 3.0 * 0.1;
    println!("{a} {b} {exact}");
    assert!((a / exact - 1.0).abs() < 0.01 && (b / exact - 1.0).abs() < 0.01);
    assert!((a / b - 1.0).abs() < 2e-3);
}

fn fan() -> FanCurve {
    FanCurve {
        direction: DVec3::X,
        thickness: 0.15,
        rise: 16.0,
        most: 1.0,
    }
}

/// The fan of [`a_fan_blows_from_still_air`] by its curve: `16 (1 - Q²)` are
/// the `16 Q²` that become motion.
#[test]
fn a_fan_finds_its_point() {
    let mut case = Case::new(FLUID)
        .with(IN, Condition::OpenAir(0.0, Entering::default()))
        .with(OUT, Condition::OpenAir(0.0, Entering::default()));
    case.zones = vec![Zone {
        shape: slab(0.97, 1.12),
        rule: Rule::FanCurve(fan()),
    }];
    let f = run(&duct(), &case);
    let flow = f.opening(IN).unwrap().volume_flow;
    assert!((flow - 0.5f64.sqrt()).abs() < 0.01, "{flow}");
}

/// With a grille of 3 at the end a rise of 16 Pa is four times the dynamic
/// pressure.
#[test]
fn a_grille_takes_its_part() {
    let end = |loss| Condition::Grille {
        pressure: 0.0,
        loss,
        entering: Entering::default(),
    };
    let mut case = Case::new(FLUID).with(IN, end(0.0)).with(OUT, end(3.0));
    case.zones = vec![Zone {
        shape: slab(0.97, 1.12),
        rule: Rule::Fan {
            direction: DVec3::X,
            rise: 16.0,
            thickness: 0.15,
        },
    }];
    let f = run(&duct(), &case);
    let flow = f.opening(IN).unwrap().volume_flow;
    assert!((flow - 0.5).abs() < 0.005, "{flow}");
}

/// A loss along the flow alone is that of a filter, whichever way it is told.
#[test]
fn a_loss_by_direction() {
    let mut case = Case::new(FLUID)
        .with(IN, Condition::VolumeFlow(0.75, Entering::default()))
        .with(OUT, Condition::MeanPressure(0.0, Entering::default()));
    case.zones = vec![Zone {
        shape: slab(0.93, 1.18),
        rule: Rule::Guided {
            viscous: DMat3::ZERO,
            inertial: DMat3::from_cols(DVec3::X * 4.0, DVec3::ZERO, DVec3::ZERO),
        },
    }];
    let f = run(&duct(), &case);
    let loss = f.pressure_loss(IN, OUT).unwrap();
    assert!((loss / 9.0 - 1.0).abs() < 2e-3, "{loss}");
}
