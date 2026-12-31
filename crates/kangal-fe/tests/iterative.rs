// SPDX-License-Identifier: AGPL-3.0-or-later
//! The iterative solution against the factorisation on parabolic meshes:
//! thin parts, curved elements, sliders, enforced displacements; and what
//! stops or refuses it (docs/design/simulation-core.md).

use kangal_fe::*;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;
use kangal_linsolve::SolveError;
use std::cell::Cell;

const STEEL: Material = Material {
    e: 200_000.0,
    nu: 0.3,
};

fn iterate() -> SolveOptions<'static> {
    SolveOptions {
        direct_corner_nodes: 0,
        ..SolveOptions::default()
    }
}

/// A plate `l` long, 20 wide and `t` thick, held at one end, loaded across at
/// the other.
fn plate(l: f64, t: f64, cells: [usize; 3]) -> (Mesh, Problem) {
    let mesh = box_tet4(
        &linspace(0.0, l, cells[0]),
        &linspace(0.0, 20.0, cells[1]),
        &linspace(0.0, t, cells[2]),
    )
    .to_tet10();
    let mut p = Problem::new(STEEL);
    p.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    p.traction_on_faces(&mesh, [0.0, 0.1, 1.0], |f| {
        f.iter().all(|q| (q[0] - l).abs() < 1e-9)
    });
    (mesh, p)
}

/// The largest difference relative to the largest value.
fn difference(a: &[f64], b: &[f64]) -> f64 {
    let size = b.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
    let off = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    off.fold(0.0, f64::max) / size
}

fn same(mesh: &Mesh, p: &Problem) {
    let direct = solve(mesh, p).unwrap();
    let iterative = solve_with(mesh, p, &iterate()).unwrap();
    let u = difference(&iterative.displacement, &direct.displacement);
    let r = difference(&iterative.reaction, &direct.reaction);
    println!("displacement {u:.1e}, reaction {r:.1e}");
    assert!(u < 1e-6 && r < 1e-6, "{u} {r}");
}

/// One element through the thickness, 100 times as long as thick: the coarse
/// functions alone would be far too stiff.
#[test]
fn a_thin_plate_agrees_with_the_factorisation() {
    let (mesh, p) = plate(100.0, 1.0, [30, 6, 1]);
    same(&mesh, &p);
}

/// A quarter tube (curved mid-side nodes) on three sliding faces, one of them
/// the inner cylinder, and pushed along by an enforced displacement.
#[test]
fn a_curved_part_on_sliders_agrees_with_the_factorisation() {
    let mut mesh = box_tet4(
        &linspace(10.0, 12.0, 1),
        &linspace(0.0, 1.0, 6),
        &linspace(0.0, 40.0, 10),
    )
    .to_tet10();
    let angle = |y: f64| y * std::f64::consts::FRAC_PI_2;
    mesh.map_nodes(|q| [q[0] * angle(q[1]).cos(), q[0] * angle(q[1]).sin(), q[2]]);
    let mut p = Problem::new(STEEL);
    for &n in &mesh.node_sets["x0"] {
        let q = mesh.nodes[n as usize];
        p.slides.push((n, [q[0], q[1], 0.0]));
    }
    for (set, normal) in [("y0", [0.0, 1.0, 0.0]), ("y1", [1.0, 0.0, 0.0])] {
        for &n in &mesh.node_sets[set] {
            p.slides.push((n, normal));
        }
    }
    for &n in &mesh.node_sets["z0"] {
        p.slides.push((n, [0.0, 0.0, 1.0]));
    }
    p.traction_on_faces(&mesh, [0.0, 0.0, 5.0], |f| {
        f.iter().all(|q| (q[2] - 40.0).abs() < 1e-9)
    });
    same(&mesh, &p);

    let (mesh, mut p) = plate(60.0, 3.0, [12, 4, 1]);
    p.restrain_set(&mesh, "x1", [false, false, true], 0.5)
        .unwrap();
    same(&mesh, &p);
}

/// The cantilever turned about all three axes, so nothing lies along the
/// global ones.
#[test]
fn a_turned_thin_part_agrees_with_the_factorisation() {
    let (mut mesh, _) = plate(120.0, 1.5, [30, 5, 1]);
    let (s, c) = 0.7f64.sin_cos();
    mesh.map_nodes(|q| {
        let q = [c * q[0] - s * q[1], s * q[0] + c * q[1], q[2]];
        [q[0], c * q[1] - s * q[2], s * q[1] + c * q[2]]
    });
    let mut p = Problem::new(STEEL);
    p.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    for &node in &mesh.node_sets["x1"] {
        let force = [0.3, -1.0, 0.8];
        p.loads.push(Load::Nodal { node, force });
    }
    same(&mesh, &p);
}

#[test]
fn both_solutions_can_be_stopped() {
    let (mesh, p) = plate(100.0, 2.0, [20, 6, 2]);
    for direct in [0, usize::MAX] {
        let asked = Cell::new(0);
        let count = || {
            asked.set(asked.get() + 1);
            false
        };
        let run = |stopped: &dyn Fn() -> bool| {
            let options = SolveOptions {
                direct_corner_nodes: direct,
                memory: usize::MAX,
                stopped,
            };
            solve_with(&mesh, &p, &options)
        };
        run(&count).unwrap();
        // Stopped at every tenth of the questions of the whole run.
        let all = asked.get();
        assert!(all > 3);
        for part in 0..10 {
            let at = 1 + part * (all - 1) / 10;
            asked.set(0);
            let stop = || {
                asked.set(asked.get() + 1);
                asked.get() >= at
            };
            let out = run(&stop);
            assert_eq!(out.unwrap_err(), FeError::Solve(SolveError::Stopped));
            assert_eq!(asked.get(), at, "nothing goes on after it");
        }
    }
}

/// A factor above the memory limit changes to the iteration; a coarse one
/// above it is refused, and so is a part that is not held.
#[test]
fn the_memory_limit_and_a_loose_part() {
    let (mesh, mut p) = plate(100.0, 4.0, [24, 5, 2]);
    let limit = |memory| SolveOptions {
        memory,
        ..SolveOptions::default()
    };
    let tight = solve_with(&mesh, &p, &limit(3_000_000)).unwrap();
    let free = solve(&mesh, &p).unwrap();
    assert_ne!(tight.displacement, free.displacement, "solved another way");
    assert!(difference(&tight.displacement, &free.displacement) < 1e-6);
    assert!(matches!(
        solve_with(&mesh, &p, &limit(1000)),
        Err(FeError::Solve(SolveError::TooLarge(n))) if n > 1000
    ));
    p.restraints.clear();
    assert!(matches!(
        solve_with(&mesh, &p, &iterate()),
        Err(FeError::Solve(_))
    ));
}
