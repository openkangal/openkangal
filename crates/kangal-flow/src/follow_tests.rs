// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cells that follow a layer through a flat square, against even cells
//! (docs/design/flow-following.md).

use super::*;
use crate::{build, Fineness, Marks, NoWalls, Room, Slab};

const BY: Measures = Measures {
    speed: 1.0,
    pressure: 0.0,
    temperature: 0.0,
};

/// A thin layer that winds through the square.
fn layer(p: DVec3) -> f64 {
    ((p.y - 0.5 - 0.1 * (std::f64::consts::TAU * p.x).sin()) / 0.02).tanh()
}

fn square(size: f64, marks: Marks) -> (Mesh, Vec<f64>, Flow) {
    let room = Room::Box {
        low: DVec3::ZERO,
        high: DVec3::new(1.0, 1.0, 1.0),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let fine = Fineness {
        slab: Some(Slab {
            axis: 2,
            low: 0.0,
            high: size,
        }),
        marks,
        ..Fineness::even(size)
    };
    let region = build(&NoWalls, &room, &fine, &|| false).unwrap();
    let flow = Flow {
        velocity: (region.mesh.centre.iter())
            .map(|c| DVec3::X * layer(*c))
            .collect(),
        pressure: vec![0.0; region.mesh.fluid],
        ..Flow::default()
    };
    (region.mesh, region.cubes, flow)
}

/// The mean of what the straight lines in the cells are off, at places thrown evenly.
fn error(mesh: &Mesh, flow: &Flow) -> f64 {
    let slope = Slopes::of(mesh).slope(mesh, &|c| flow.velocity[c].x);
    let reader = crate::Reader::new(mesh);
    let count = 60_000;
    let part = |i: usize, by: f64| (0.5 + i as f64 * by).fract();
    let one = |i: usize| {
        let z = mesh.centre[0].z;
        let p = DVec3::new(part(i, 0.754_877_666), part(i, 0.569_840_291), z);
        let c = reader.around(p).0[0].0 as usize;
        (layer(p) - flow.velocity[c].x - slope[c].dot(p - mesh.centre[c])).abs()
    };
    (0..count).map(one).sum::<f64>() / count as f64
}

/// 65536 even cells are off by 6.8e-5: a fifth of them is as good where they follow the layer.
/// A round more would take twice as many again and be better than those.
#[test]
fn cells_that_follow_a_layer_do_with_a_fifth() {
    let (mut mesh, mut cubes, mut flow) = square(1.0 / 16.0, Marks::default());
    assert_eq!(mesh.fluid, 256);
    let even = error(&mesh, &flow);
    assert!((even / 2.95e-2 - 1.0).abs() < 0.2, "{even}");
    let mut marks = Vec::new();
    let mut errors = vec![even];
    for _ in 0..6 {
        let own = jumps(&flow, &mesh, &BY);
        let budget = Budget {
            share: Budget::SHARE,
            more: 1_000_000,
            pieces: 4,
            least: 0.0,
        };
        let which = to_halve(&flow, &mesh, (&own, &cubes), (For::Picture, 1.0), &budget);
        marks.extend(which.iter().map(|c| (mesh.centre[*c], 0.5 * cubes[*c])));
        (mesh, cubes, flow) = square(1.0 / 16.0, Marks::new(marks.clone()));
        errors.push(error(&mesh, &flow));
        println!("{} {:e}", mesh.fluid, errors[errors.len() - 1]);
    }
    assert!(mesh.fluid < 16_000, "{}", mesh.fluid);
    assert!(errors[6] < 9e-5, "{errors:?}");
}

/// Where all goes straight nothing is wrong, and the budget is kept.
#[test]
fn a_straight_flow_asks_for_nothing() {
    let (mesh, cubes, mut flow) = square(0.125, Marks::default());
    for (u, c) in flow.velocity.iter_mut().zip(&mesh.centre) {
        *u = DVec3::new(2.0 * c.x - c.y, c.x, 0.0);
    }
    assert!(jumps(&flow, &mesh, &BY).iter().all(|j| *j < 1e-6));
    let (mesh, _, flow) = square(0.125, Marks::default());
    let own = jumps(&flow, &mesh, &BY);
    let budget = Budget {
        share: 1.0,
        more: 30,
        pieces: 4,
        least: 0.0,
    };
    let which = to_halve(&flow, &mesh, (&own, &cubes), (For::Numbers, 1.0), &budget);
    assert_eq!(which.len(), 10);
}
