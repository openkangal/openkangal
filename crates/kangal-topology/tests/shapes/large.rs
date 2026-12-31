// SPDX-License-Identifier: AGPL-3.0-or-later
//! A million voxels.

use glam::DVec3;
use kangal_topology::elastic::stiffness::isotropic;
use kangal_topology::elastic::{Force, Model};
use kangal_topology::{optimise, Cell, Goal, Load, Over, Problem, Run, Shape};
use kangal_voxel::Frame;
use std::time::Instant;

/// `cargo test --release -p kangal-topology --test shapes -- --ignored
/// --nocapture`: the time of a round, for docs/design/topology-optimisation.md.
#[test]
#[ignore = "minutes and 1 GB"]
fn a_million_voxels() {
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: 1.0,
        dims: [160, 80, 80],
    };
    let mut model = Model::new(frame);
    model.hold_where(|p| p.x == 0.0, [true; 3]);
    let nodes = model.nodes_where(|p| p.x == 160.0 && p.y == 40.0 && (p.z - 40.0).abs() < 6.0);
    let problem = Problem {
        cells: vec![Cell::Free; frame.len()],
        loads: vec![Load::new(Force::on_nodes(&nodes, DVec3::Y * -5000.0))],
        model,
        material: isotropic(70_000.0, 0.33),
        goal: Goal::Stiffest {
            volume: 0.2,
            over: Over::All,
        },
        shape: Shape::new(4.0),
        run: Run {
            rounds: 25,
            ..Run::default()
        },
    };
    let start = Instant::now();
    let mut last = start;
    let done = optimise(
        &problem,
        None,
        &mut |r| {
            let now = Instant::now();
            println!(
                "{}: {:.1} s, volume {:.3}, compliance {:.1}",
                r.number,
                (now - last).as_secs_f64(),
                r.volume,
                r.compliance[0]
            );
            last = now;
        },
        &|| false,
    )
    .unwrap();
    println!(
        "{:.0} s in all, compliance {:?}, full {:?}, undecided {:.3}",
        start.elapsed().as_secs_f64(),
        done.compliance,
        done.full_compliance,
        done.undecided
    );
    assert!((done.volume - 0.2).abs() < 0.01);
    assert!(done.compliance[0] < 5.0 * done.full_compliance[0]);
}
