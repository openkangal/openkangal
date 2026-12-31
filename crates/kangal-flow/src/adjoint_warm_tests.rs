// SPDX-License-Identifier: AGPL-3.0-or-later
//! The balances of the heat a flow carries, gone through backwards, against small steps of all
//! that goes into them.

use super::{spreads, WarmBack, Warmth};
use crate::adjoint::back::{Each, Seeds};
use crate::adjoint::goal::Goal;
use crate::adjoint::settled::Settled;
use crate::adjoint::shape::ByShape;
use crate::adjoint::tests::{mixed_room, Mixed, FLUID};
use crate::heat::HeatField;
use crate::scheme::Cells;
use crate::solve::{Edges, Medium, Slopes, State, ZoneShares};
use crate::{Case, Condition, Entering, Fluid, Heat, Mesh, Place, Rule, Shape, Velocity, Wall};
use crate::{WallHeat, Zone};
use glam::DVec3;

/// What the heat hangs on.
#[derive(Clone)]
struct At {
    t: Vec<f64>,
    flux: Vec<f64>,
    out: Vec<f64>,
    flow: Each,
}

/// The room of the other tests with all kinds of walls and a heater.
fn warm_room() -> (Mesh, Case, At) {
    let (mesh, mut case, flow) = mixed_room();
    let warm = |heat| {
        Condition::Wall(Wall {
            heat,
            ..Wall::default()
        })
    };
    let enters = |temperature| Entering {
        temperature,
        ..Entering::default()
    };
    let v = Velocity::Vector(DVec3::new(0.8, 0.1, 0.0));
    case = case
        .with(Place::Side(0), Condition::VolumeFlow(0.7, enters(10.0)))
        .with(Place::Side(1), Condition::OpenAir(0.3, enters(15.0)))
        .with(Place::Side(2), Condition::Velocity(v, enters(25.0)))
        .with(Place::Side(3), warm(WallHeat::Temperature(40.0)))
        .with(Place::Side(4), warm(WallHeat::Flux(6.0)))
        .with(Place::Wall(7), warm(WallHeat::Film(2.0, 50.0)));
    case.heat = Heat::Carried;
    case.zones.remove(0);
    case.zones.push(Zone {
        shape: Shape::Everywhere,
        rule: Rule::Heated(3.0),
    });
    let mut r = Mixed(17);
    let at = At {
        t: (0..mesh.fluid).map(|_| 25.0 + 10.0 * r.next()).collect(),
        flux: mesh.faces.iter().map(|_| 0.05 * r.next()).collect(),
        out: (mesh.bounds.iter())
            .map(|b| match b.place {
                Place::Side(0) | Place::Side(2) => -0.02 + 0.01 * r.next(),
                // Little of it comes back in: else the squares do not add up to an evenness.
                Place::Side(1) => 0.03 * r.next() + 0.022,
                _ => 0.0,
            })
            .collect(),
        flow,
    };
    (mesh, case, at)
}

/// With the heat of the case `at` these values, and a boundary that agrees with them.
fn with<T>(mesh: &Mesh, case: &Case, at: &At, run: impl FnOnce(&Settled, &Warmth) -> T) -> T {
    let cells = Cells::fluid(mesh);
    let edges = Edges::new(mesh, &cells, case).unwrap();
    let zones = ZoneShares::new(&cells, &case.zones);
    let slopes = Slopes::new(&cells, &edges);
    let medium = Medium::even(&cells, &case.fluid);
    let mut s = State::at_rest(&cells, &edges, &medium);
    s.u.clone_from(&at.flow.u);
    s.p.clone_from(&at.flow.p);
    s.flux.clone_from(&at.flux);
    s.flux_out.clone_from(&at.out);
    let rises = vec![1.0; cells.count()];
    let parts = (&cells, &edges, &zones, &slopes);
    let of = Settled::new(parts, case.fluid, None, s, case.drive, rises, None);
    let field = HeatField::new(mesh, case, &edges, &[]);
    let brings: Vec<f64> = edges.entering.iter().map(|e| e.temperature).collect();
    let mut made = vec![0.0; cells.count()];
    zones.heat(&cells, &mut made);
    let make = |on: Vec<f64>| {
        let known = (at.t.clone(), on);
        let held = field.edges().to_vec();
        Warmth::new(&of, &case.fluid, known, held, brings.clone(), made.clone())
    };
    let mut warm = make(cells.bounds.iter().map(|b| at.t[b.cell as usize]).collect());
    for _ in 0..60 {
        let on = (0..cells.bounds.len()).map(|i| warm.told(&of, i)[0]);
        warm = make(on.collect());
    }
    run(&of, &warm)
}

fn goals() -> [Goal; 4] {
    [
        Goal::Temperature(vec![Place::Side(1)]),
        Goal::UnevenTemperature(vec![Place::Side(1)]),
        Goal::HottestWall(vec![Place::Side(4), Place::Wall(7)]),
        Goal::WallHeat(vec![Place::Side(3), Place::Side(4), Place::Wall(7)]),
    ]
}

/// The weighted balances and the result together.
fn sum(mesh: &Mesh, case: &Case, at: &At, z: &[f64], goal: &Goal) -> f64 {
    with(mesh, case, at, |of, warm| {
        let left: f64 = warm.left(of).iter().zip(z).map(|(l, z)| l * z).sum();
        left + goal.aim(of, &[], Some(warm)).unwrap().value
    })
}

/// How that changes: with the temperatures, the flow, and the cells.
fn told(
    (mesh, case, at): (&Mesh, &Case, &At),
    z: &[f64],
    goal: &Goal,
) -> (WarmBack, Seeds, ByShape) {
    with(mesh, case, at, |of, warm| {
        let mut aim = goal.aim(of, &[], Some(warm)).unwrap();
        let seeds = aim.warm.take().unwrap();
        let back = warm.back(of, z, Some(&seeds));
        warm.into_flow(of, z, &back, &mut aim.seeds);
        let mut shape = ByShape {
            volume: vec![0.0; mesh.fluid],
            faces: vec![[DVec3::ZERO; 3]; mesh.faces.len()],
            bounds: vec![[DVec3::ZERO; 2]; mesh.bounds.len()],
            centre: Vec::new(),
            places: Vec::new(),
        };
        warm.by_shape(of, z, (&back, &seeds), &mut shape);
        (back, aim.seeds, shape)
    })
}

#[test]
fn going_backwards_agrees_with_small_steps_of_the_heat() {
    let (mesh, case, at) = warm_room();
    let mut r = Mixed(23);
    let mut wrong = 0;
    for goal in goals() {
        let z: Vec<f64> = (0..mesh.fluid).map(|_| r.next()).collect();
        let (back, seeds, _) = told((&mesh, &case, &at), &z, &goal);
        // The temperatures, what passes the faces, and what passes the openings.
        for kind in 0..3 {
            let by = [&back.t, &seeds.flux, &seeds.q][kind];
            let mut way: Vec<f64> = by.iter().map(|_| r.next()).collect();
            if kind == 2 {
                let closed = mesh.bounds.iter().map(|b| match b.place {
                    Place::Side(0..=2) => 0.01,
                    _ => 0.0,
                });
                way.iter_mut().zip(closed).for_each(|(w, c)| *w *= c);
            }
            let near = |e: f64| {
                let mut to = at.clone();
                let own = match kind {
                    0 => &mut to.t,
                    1 => &mut to.flux,
                    _ => &mut to.out,
                };
                own.iter_mut().zip(&way).for_each(|(v, w)| *v += e * w);
                sum(&mesh, &case, &to, &z, &goal)
            };
            let e = 1e-6;
            let steps = (near(e) - near(-e)) / (2.0 * e);
            let own: f64 = by.iter().zip(&way).map(|(b, w)| b * w).sum();
            println!("{goal:?} {kind}: {own} {steps}");
            wrong += usize::from((own - steps).abs() > 1e-4 * steps.abs().max(1.0));
        }
    }
    assert_eq!(wrong, 0);
}

#[test]
fn going_backwards_agrees_with_small_steps_of_warm_cells() {
    let (mut mesh, mut case, at) = warm_room();
    // What a turning zone sweeps is told apart (`turning.rs`).
    case.zones.remove(0);
    let mut r = Mixed(29);
    // Even cells stand just where a limit begins to hold: a step to one side tells another
    // slope than one to the other.
    for b in &mut mesh.bounds {
        b.offset += r.way() * 1e-3;
    }
    let mut wrong = 0;
    for goal in goals() {
        let z: Vec<f64> = (0..mesh.fluid).map(|_| r.next()).collect();
        let (_, _, shape) = told((&mesh, &case, &at), &z, &goal);
        for kind in 0..6 {
            let count = mesh.faces.len() + mesh.bounds.len() + mesh.fluid;
            let ways: Vec<DVec3> = (0..count).map(|_| r.way() * 0.02).collect();
            let of_piece = |i: usize| match (kind, mesh.bounds[i].place) {
                (4, Place::Wall(_)) => ways[i] * 0.1,
                // The sides are flat: a piece of them only grows.
                (4, _) => (ways[i] * 0.1).project_onto(mesh.bounds[i].area),
                _ => ways[i],
            };
            let of_face = |i: usize| ways[i] * if kind == 1 { 0.1 } else { 1.0 };
            let near = |e: f64| {
                let mut m = mesh.clone();
                match kind {
                    0 => (m.volume.iter_mut().take(mesh.fluid).zip(&ways))
                        .for_each(|(v, w)| *v += e * w.x * 0.1),
                    1..=3 => {
                        for (i, f) in m.faces.iter_mut().enumerate() {
                            let to = [&mut f.area, &mut f.start, &mut f.end];
                            *to.into_iter().nth(kind - 1).unwrap() += of_face(i) * e;
                        }
                    }
                    _ => {
                        for (i, b) in m.bounds.iter_mut().enumerate() {
                            let to = [&mut b.area, &mut b.offset];
                            *to.into_iter().nth(kind - 4).unwrap() += of_piece(i) * e;
                        }
                    }
                }
                sum(&m, &case, &at, &z, &goal)
            };
            let own: f64 = match kind {
                0 => (shape.volume.iter().zip(&ways))
                    .map(|(v, w)| v * w.x * 0.1)
                    .sum(),
                1..=3 => (0..mesh.faces.len())
                    .map(|i| of_face(i).dot(shape.faces[i][kind - 1]))
                    .sum(),
                _ => (0..mesh.bounds.len())
                    .map(|i| of_piece(i).dot(shape.bounds[i][kind - 4]))
                    .sum(),
            };
            let e = 1e-6;
            let steps = (near(e) - near(-e)) / (2.0 * e);
            println!("{goal:?} {kind}: {own} {steps}");
            wrong += usize::from((own - steps).abs() > 1e-4 * steps.abs().max(1.0));
        }
    }
    assert_eq!(wrong, 0);
}

/// In the film, between and in the layer.
#[test]
fn the_slopes_of_the_heat_at_a_wall_are_those_of_small_steps() {
    let fluid = Fluid {
        viscosity: 2e-5,
        conductivity: 0.026,
        heat_capacity: 1006.0,
        ..FLUID
    };
    for (speed, apart) in [(1.0, 2e-4), (8.0, 1e-3), (8.0, 0.02)] {
        let of = |speed: f64, apart: f64| spreads(&fluid, speed, apart, [3e-4, 0.0, 0.0]);
        let own = of(speed, apart);
        let e = 1e-4;
        let by_speed =
            (of(speed * (1.0 + e), apart)[0] - of(speed * (1.0 - e), apart)[0]) / (2.0 * e * speed);
        let by_apart =
            (of(speed, apart * (1.0 + e))[0] - of(speed, apart * (1.0 - e))[0]) / (2.0 * e * apart);
        for (own, steps, size) in [(own[1], by_speed, speed), (own[2], by_apart, apart)] {
            let small = 1e-3 * steps.abs() + 1e-6 * fluid.conductivity / size;
            assert!(
                (own - steps).abs() < small,
                "{speed} {apart}: {own} {steps}"
            );
        }
    }
    // Still fluid leads heat by itself alone.
    let still = spreads(&fluid, 0.0, 0.01, [2e-5, 0.0, 0.0]);
    assert_eq!(still, [fluid.conductivity, 0.0, 0.0]);
}
