// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flat problems: a sheet one voxel thick that bears in its plane.

use glam::DVec3;
use kangal_topology::elastic::stiffness::plane_stress;
use kangal_topology::elastic::{Force, Model};
use kangal_topology::{optimise, Cell, Goal, Load, Outcome, Over, Problem, Run, Shape};
use kangal_voxel::Frame;

/// A sheet of `wide` by `high` voxels of side 1 from the origin.
pub fn sheet(wide: usize, high: usize, young: f64) -> Problem {
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: 1.0,
        dims: [wide, high, 1],
    };
    let mut model = Model::new(frame);
    model.hold_plane();
    Problem {
        cells: vec![Cell::Free; frame.len()],
        model,
        material: plane_stress(young, 0.3),
        loads: Vec::new(),
        goal: stiffest(0.5),
        shape: Shape::new(3.0),
        run: Run::default(),
    }
}

pub fn stiffest(volume: f64) -> Goal {
    Goal::Stiffest {
        volume,
        over: Over::All,
    }
}

/// `total` on the nodes for whose places in the plane `pick` says so.
pub fn force(problem: &Problem, pick: impl Fn(f64, f64) -> bool, total: DVec3) -> Load {
    let nodes = problem.model.nodes_where(|p| pick(p.x, p.y));
    assert!(!nodes.is_empty(), "no node there");
    Load::new(Force::on_nodes(&nodes, total))
}

pub fn run(problem: &Problem) -> Outcome {
    let done = optimise(problem, None, &mut |_| {}, &|| false).unwrap();
    println!("{}", picture(&done));
    let quality = done.quality(problem);
    println!("{quality:?} {:?}", quality.remarks());
    assert!(quality.unbalanced < 1e-5 && quality.pieces == 1);
    println!(
        "{} rounds, settled {}, volume {:.4}, compliance {:?}, limits {:?}, undecided {:.3}",
        done.rounds, done.settled, done.volume, done.compliance, done.limits, done.undecided
    );
    done
}

/// The sheet in letters, every second voxel.
pub fn picture(o: &Outcome) -> String {
    let [nx, ny, _] = o.density.frame().dims;
    let mut out = String::new();
    for j in (0..ny).rev().step_by(2) {
        for i in 0..nx {
            let d = o.density.get([i, j, 0]);
            out.push([' ', '.', ':', 'o', '#'][(d * 4.0).round() as usize]);
        }
        out.push('\n');
    }
    out
}
