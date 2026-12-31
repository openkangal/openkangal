// SPDX-License-Identifier: AGPL-3.0-or-later
//! Times of a model with 100,000 nodes:
//! `cargo test --release -p kangal-heat --test times -- --ignored --nocapture`.

mod common;

use common::*;
use kangal_heat::*;
use std::time::Instant;

#[test]
#[ignore = "a measurement"]
fn the_time_of_100_000_nodes() {
    let mesh = block([0.0; 3], [120.0, 80.0, 60.0], [28, 22, 18], true);
    println!(
        "{} nodes, {} elements",
        mesh.nodes.len(),
        mesh.element_count()
    );
    let curve = Curve::new(vec![[293.0, 50.0], [693.0, 40.0]]).expect("a curve");
    let steel = |k: Curve| HeatMaterial {
        conductivity: Conductivity::Same(k),
        capacity: Some(3.6.into()),
    };
    let model = |k: Curve| HeatModel {
        bodies: vec![body("Block", mesh.clone(), steel(k))],
        conditions: vec![
            act("Hot", 0, "x0", held(600.0)),
            act("Air", 0, "z1", fluid(0.05, 293.0)),
        ],
        ..HeatModel::default()
    };
    for (name, k) in [("constant", 50.0.into()), ("over temperature", curve)] {
        let m = model(k);
        for direct_nodes in [0, usize::MAX] {
            let options = SolveOptions {
                direct_nodes,
                ..SolveOptions::default()
            };
            let start = Instant::now();
            let state = steady(&m, &options).expect("a state");
            println!(
                "steady, {name}, direct {}: {:.1} s, {} rounds",
                direct_nodes > 0,
                start.elapsed().as_secs_f64(),
                state.iterations
            );
        }
        let mut time = span(600.0, 293.0);
        time.keep = Keep::Even(10);
        let start = Instant::now();
        let h = run(&m, &time);
        println!(
            "600 s, {name}: {:.1} s, {:?}",
            start.elapsed().as_secs_f64(),
            h.quality.steps
        );
    }
}
