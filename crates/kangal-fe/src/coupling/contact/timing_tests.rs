// SPDX-License-Identifier: AGPL-3.0-or-later
//! How long a bolted seat takes: a block on a plate with four preloaded
//! bolts and a bar glued on top, on generated meshes. Ignored: run one alone
//! with `--ignored --nocapture`. `CELLS` (default 8) sets the size: cells
//! along the block; `THREADS` (default 4) how many processors it may take;
//! `FULL_LINES` (default all) up to how many lines a full matrix is used.
//! Design: `docs/design/mesh-connections.md`, "Contact".

use super::*;
use crate::coupling::test_parts::block;
use crate::coupling::zone::Zone;
use crate::coupling::{
    Link, LinkKind, ModeRequest, Model, ModelOptions, ModelSolution, Point, Section, Tie, TieKind,
};
use crate::{Material, Problem};
use std::time::Instant;

const STEEL: Material = Material {
    e: 210_000.0,
    nu: 0.3,
};
const PRELOAD: f64 = 12_000.0;

fn setting(name: &str, usual: usize) -> usize {
    let own = std::env::var(name).ok();
    own.and_then(|s| s.parse().ok()).unwrap_or(usual)
}

/// `law`: how the block stands on the plate; `None`: glued.
pub(super) fn seat(n: usize, law: Option<ContactLaw>) -> Model {
    let mut model = Model::default();
    let across = |a: usize| (n * a).div_ceil(10);
    let plate = block(
        [-60.0, -70.0, 0.0],
        [60.0, 70.0, 15.0],
        [across(15), across(17), across(2)],
        true,
    );
    let mut problem = Problem::new(STEEL);
    for side in ["x0", "x1"] {
        problem.restrain_set(&plate, side, [true; 3], 0.0).unwrap();
    }
    model.body("Plate", plate, problem);
    let cells = [n, across(13), across(4)];
    let upper = block([-40.0, -52.0, 15.0], [40.0, 52.0, 45.0], cells, true);
    model.body("Block", upper, Problem::new(STEEL));
    let bar = block(
        [-60.0, -15.0, 45.0],
        [60.0, 15.0, 65.0],
        [across(14), across(4), across(3)],
        true,
    );
    let mut problem = Problem::new(STEEL);
    problem
        .force_on_side_set(&bar, "x1", [1_500.0, 2_500.0, 6_000.0])
        .unwrap();
    model.body("Bar", bar, problem);
    let glue = [FaceRef::new(1, "z1"), FaceRef::new(2, "z0")];
    let [first, second] = glue;
    (model.ties).push(Tie::new("Glue", first, second, TieKind::Bonded));
    let [first, second] = [FaceRef::new(0, "z1"), FaceRef::new(1, "z0")];
    match law {
        Some(law) => {
            model.bodies[1].floats = true;
            model.bodies[2].floats = true;
            let seat = Contact::new("Seat", first, second, law);
            model.contacts.push(seat);
        }
        None => model
            .ties
            .push(Tie::new("Seat", first, second, TieKind::Bonded)),
    }
    for (i, (x, y)) in [(28.0, 40.0), (-28.0, 40.0), (-28.0, -40.0), (28.0, -40.0)]
        .into_iter()
        .enumerate()
    {
        let ends = [(1, "z1", 45.0), (0, "z0", 0.0)].map(|(body, face, z)| {
            let name = format!("Bolt {i} at {face}");
            let point = model.point(Point::new(name.clone(), [x, y, z]));
            model.links.push(Link {
                name,
                point,
                face: FaceRef::new(body, face),
                kind: LinkKind::Spreading,
                zone: Some(Zone {
                    point: [x, y, z],
                    axis: [0.0, 0.0, 1.0],
                    radius: 9.0,
                    reach: 1.0,
                }),
            });
            point
        });
        model.bolts.push(crate::coupling::Bolt {
            name: format!("Bolt {i}"),
            ends,
            section: Section::round(10.0),
            material: STEEL,
            preload: Some(PRELOAD),
        });
    }
    model
}

fn say(what: &str, r: &ModelSolution) {
    let u = r.bodies.iter().flat_map(|b| &b.solution.displacement);
    let largest = u.fold(0.0f64, |m, x| m.max(x.abs()));
    let c = &r.contacts[0];
    println!(
        "on {what}: {} steps, u {largest:.10e}, force {:.10e}, pressure {:.10e}, area {:.8e}",
        r.steps, c.carried.force[2], c.pressure, c.area
    );
    let tension = r.bolts.iter().map(|b| format!("{:.10e}", b.tension));
    println!("on bolts {}", tension.collect::<Vec<_>>().join(" "));
}

fn time_of(law: ContactLaw) {
    limit();
    let model = seat(setting("CELLS", 8), Some(law));
    let nodes: usize = model.bodies.iter().map(|b| b.mesh.nodes.len()).sum();
    let clock = Instant::now();
    // `FULL` lines at most go through a full matrix.
    let full = setting("FULL_LINES", usize::MAX);
    let r = (model.solve_by(&ModelOptions::default(), full, &mut |_| true)).unwrap();
    println!(
        "\non {law:?}: {nodes} nodes, {:.2} s",
        clock.elapsed().as_secs_f64()
    );
    say("result", &r);
    // The bolts pull what the seat and the load push.
    let pull: f64 = r.bolts.iter().map(|b| b.tension).sum();
    let seat = r.contacts[0].carried.force[2];
    assert!(
        (pull - seat.abs() - 6_000.0).abs() < 1e-3 * pull,
        "{pull} {seat}"
    );
}

#[test]
#[ignore = "a measurement"]
fn the_time_of_a_touching_seat() {
    time_of(ContactLaw::Smooth);
}

#[test]
#[ignore = "a measurement"]
fn the_time_of_a_seat_with_friction() {
    time_of(ContactLaw::Friction(0.15));
}

#[test]
#[ignore = "a measurement"]
fn the_time_of_a_rough_seat() {
    time_of(ContactLaw::Rough);
}

fn time_of_modes(direct_nodes: usize) {
    limit();
    let model = seat(setting("CELLS", 8), None);
    let nodes: usize = model.bodies.iter().map(|b| b.mesh.nodes.len()).sum();
    let clock = Instant::now();
    let request = ModeRequest {
        densities: &[7.85e-9; 3],
        count: 10,
        free: &[],
        stress: None,
    };
    let options = ModelOptions {
        direct_nodes,
        ..ModelOptions::default()
    };
    let found = model.modes(&request, &options).unwrap();
    println!(
        "\non modes: {nodes} nodes, {:.2} s",
        clock.elapsed().as_secs_f64()
    );
    let all = found.modes.iter().map(|m| format!("{:.8e}", m.omega2));
    println!("on squares {}", all.collect::<Vec<_>>().join(" "));
}

#[test]
#[ignore = "a measurement"]
fn the_time_of_modes_with_a_factor() {
    time_of_modes(usize::MAX);
}

#[test]
#[ignore = "a measurement"]
fn the_time_of_modes_by_iteration() {
    time_of_modes(0);
}

fn limit() {
    kangal_linsolve::limit_threads(setting("THREADS", 4));
}
