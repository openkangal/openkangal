// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solver against closed forms.

use super::stiffness::{cubic, isotropic};
use super::*;
use glam::DVec3;
use kangal_voxel::Frame;

const YOUNG: f64 = 210_000.0;

fn never() -> bool {
    false
}

fn frame(dims: [usize; 3], cell: f64) -> Frame {
    Frame {
        origin: DVec3::ZERO,
        cell,
        dims,
    }
}

/// A bar held on planes of symmetry and pulled: the exact solution is
/// linear, so any grid has it.
#[test]
fn a_pulled_bar_is_exact() {
    let f = frame([24, 5, 3], 2.0);
    let mut model = Model::new(f);
    model.hold_where(|p| p.x == 0.0, [true, false, false]);
    model.hold_where(|p| p.y == 0.0, [false, true, false]);
    model.hold_where(|p| p.z == 0.0, [false, false, true]);
    let solver = Solver::new(&model, &[isotropic(YOUNG, 0.3)]).unwrap();
    let end = (0..f.len()).filter(|e| f.cube(*e)[0] == 23);
    // A constant traction loads a node by the end faces it belongs to.
    let ends = model.corners(end);
    let on: Vec<_> = ends
        .iter()
        .filter(|(n, _)| model.node(*n).x == 48.0)
        .map(|(n, w)| (*n, DVec3::X * 100.0 * f64::from(*w)))
        .collect();
    // 60 faces' corners of 100 N over 60 mm²: 100 MPa.
    let force = Force { on };
    let whole = vec![vec![1f32; f.len()]];
    let u = &solver
        .solve(
            &whole,
            &[force],
            Tolerance {
                residual: 1e-10,
                iterations: 200,
            },
            &never,
        )
        .unwrap()[0];
    let stress = 100.0;
    let tip = model.nodes_where(|p| p == DVec3::new(48.0, 10.0, 6.0))[0];
    let got = solver.at_node(u, tip);
    let want = DVec3::new(48.0, -0.3 * 10.0, -0.3 * 6.0) * stress / YOUNG;
    assert!(
        (got - want).length() < 1e-7 * want.length(),
        "{got} for {want}"
    );
    let s = solver.stresses(u, |_| Some(isotropic(YOUNG, 0.3)));
    for v in s.von_mises() {
        assert!((v - 100.0).abs() < 1e-3, "{v}");
    }
    // Two energies: 2 × ½ σ²/E V.
    let work = stress * stress / YOUNG * 48.0 * 60.0;
    assert!((u.compliance / work - 1.0).abs() < 1e-8);
    let parts: f64 = solver.energies(u, 0).iter().map(|v| f64::from(*v)).sum();
    assert!((parts / work - 1.0).abs() < 1e-6);
}

/// The tip of a cantilever by beam theory with shear, and the number of
/// iterations, which must not grow with the grid.
#[test]
fn a_cantilever_bends_as_a_beam_and_the_iterations_stay() {
    let mut counts = Vec::new();
    for per in [1, 2, 3] {
        let cell = 2.0 / per as f64;
        let f = frame([40 * per, 8 * per, 6 * per], cell);
        let mut model = Model::new(f);
        model.hold_where(|p| p.x == 0.0, [true; 3]);
        let nodes = model.nodes_where(|p| p.x == 80.0);
        let force = Force::on_nodes(&nodes, DVec3::Y * -1000.0);
        let solver = Solver::new(&model, &[isotropic(YOUNG, 0.3)]).unwrap();
        let whole = vec![vec![1f32; f.len()]];
        let u = &solver
            .solve(&whole, &[force], Tolerance::default(), &never)
            .unwrap()[0];
        counts.push(u.iterations);
        let (area, inertia) = (12.0 * 16.0, 12.0 * 16f64.powi(3) / 12.0);
        let shear = YOUNG / 2.6;
        let want =
            1000.0 * (80f64.powi(3) / (3.0 * YOUNG * inertia) + 80.0 / (5.0 / 6.0 * shear * area));
        let got = u.compliance / 1000.0;
        println!("{per}: {got} for {want}, {} iterations", u.iterations);
        // Trilinear cubes are stiff in bending; it goes with the square.
        let accept = 0.06 / (per * per) as f64 + 0.01;
        assert!((got / want - 1.0).abs() < accept, "{got} for {want}");
    }
    assert!(counts.iter().all(|n| *n <= 14), "{counts:?}");
}

/// Stiff and nearly empty voxels side by side, and a thin plate.
#[test]
fn hard_cases_converge() {
    let f = frame([48, 24, 24], 1.0);
    let mut model = Model::new(f);
    model.hold_where(|p| p.x == 0.0, [true; 3]);
    let solver = Solver::new(&model, &[isotropic(1.0, 0.3)]).unwrap();
    let nodes = model.nodes_where(|p| p.x == 48.0 && p.y < 2.0 && p.z < 2.0);
    let force = Force::on_nodes(&nodes, DVec3::Z);
    // Struts 2 voxels thick in a soft filling.
    let strut = |e: usize| {
        let at = f.cube(e);
        let near = |v: usize| v % 11 < 2;
        near(at[0]) && near(at[1]) || near(at[1]) && near(at[2]) || near(at[2]) && near(at[0])
    };
    for soft in [1e-3f32, 1e-6, 1e-9] {
        let share: Vec<f32> = (0..f.len())
            .map(|e| if strut(e) { 1.0 } else { soft })
            .collect();
        let u = solver
            .solve(
                &[share],
                std::slice::from_ref(&force),
                Tolerance::default(),
                &never,
            )
            .unwrap();
        println!("struts in {soft}: {} iterations", u[0].iterations);
        // A separate program with the same cycle in f64: 26 to 30.
        assert!(u[0].iterations < 45);
    }
    let f = frame([64, 64, 2], 1.0);
    let mut model = Model::new(f);
    model.hold_where(|p| p.x == 0.0, [true; 3]);
    let solver = Solver::new(&model, &[isotropic(1.0, 0.3)]).unwrap();
    let nodes = model.nodes_where(|p| p.x == 64.0);
    let force = Force::on_nodes(&nodes, DVec3::Z);
    let u = solver
        .solve(
            &[vec![1.0; f.len()]],
            &[force],
            Tolerance::default(),
            &never,
        )
        .unwrap();
    println!("plate: {} iterations", u[0].iterations);
    assert!(u[0].iterations < 80);
}

#[test]
fn what_cannot_be_solved_is_said() {
    let f = frame([6, 4, 4], 1.0);
    let mut model = Model::new(f);
    assert_eq!(
        Solver::new(&model, &[isotropic(1.0, 0.3)]).err(),
        Some(ElasticError::NoHold)
    );
    model.hold_where(|p| p.x == 0.0, [true; 3]);
    assert_eq!(
        Solver::new(&model, &[isotropic(f64::NAN, 0.3)]).err(),
        Some(ElasticError::Material)
    );
    let solver = Solver::new(&model, &[isotropic(1.0, 0.3)]).unwrap();
    let end = Force::on_nodes(&model.nodes_where(|p| p.x == 6.0), DVec3::Y);
    let solve = |share: Vec<f32>, force: &Force, stop: bool| {
        solver
            .solve(
                &[share],
                std::slice::from_ref(force),
                Tolerance::default(),
                &|| stop,
            )
            .err()
    };
    let half = |cut: usize| -> Vec<f32> {
        (0..f.len())
            .map(|e| if f.cube(e)[0] == cut { 0.0 } else { 1.0 })
            .collect()
    };
    assert_eq!(
        solve(half(5), &end, false),
        Some(ElasticError::ForceInEmpty)
    );
    assert_eq!(solve(half(3), &end, false), Some(ElasticError::NotHeld));
    assert_eq!(
        solve(half(9), &Force::default(), false),
        Some(ElasticError::NoForce)
    );
    assert_eq!(solve(half(9), &end, true), Some(ElasticError::Stopped));
    assert_eq!(solve(half(9), &end, false), None);
}

/// A moment spread over a patch does the work of the moment.
#[test]
fn a_spread_moment_is_that_moment() {
    let f = frame([10, 6, 4], 1.5);
    let model = Model::new(f);
    let cells = (0..f.len()).filter(|e| f.cube(*e)[0] >= 7);
    let (force, moment) = (DVec3::new(3.0, -2.0, 5.0), DVec3::new(10.0, 20.0, -7.0));
    let about = DVec3::new(20.0, 3.0, 1.0);
    let spread = model.spread(cells, force, moment, about);
    let turned: DVec3 = spread
        .on
        .iter()
        .map(|(n, f)| (model.node(*n) - about).cross(*f))
        .sum();
    assert!((spread.total() - force).length() < 1e-12);
    assert!((turned - moment).length() < 1e-10, "{turned}");
}

/// Two shares of materials add up to the material of the sum.
#[test]
fn shares_of_two_materials_add() {
    let f = frame([20, 14, 12], 1.0);
    let mut model = Model::new(f);
    model.hold_where(|p| p.x == 0.0, [true; 3]);
    let force = Force::on_nodes(&model.nodes_where(|p| p.x == 20.0), DVec3::Y);
    let (a, b) = (cubic(3.0, 1.0, 0.5), cubic(1.0, 0.4, 0.8));
    let sum = cubic(3.0 * 0.5 + 0.25, 0.5 + 0.1, 0.25 + 0.2);
    let two = Solver::new(&model, &[a, b]).unwrap();
    let one = Solver::new(&model, &[sum]).unwrap();
    let n = f.len();
    let tolerance = Tolerance::default();
    let u = two
        .solve(
            &[vec![0.5; n], vec![0.25; n]],
            std::slice::from_ref(&force),
            tolerance,
            &never,
        )
        .unwrap();
    let v = one
        .solve(&[vec![1.0; n]], &[force], tolerance, &never)
        .unwrap();
    assert!((u[0].compliance / v[0].compliance - 1.0).abs() < 1e-6);
}

#[test]
fn principal_stresses_are_the_roots() {
    let p = principal([50.0, 10.0, 0.0, 0.0, 0.0, 15.0]);
    assert!((p[0] - 55.0).abs() < 1e-9 && (p[1] - 5.0).abs() < 1e-9 && p[2].abs() < 1e-9);
    let p = principal([1.0, 2.0, 3.0, 0.4, -0.5, 0.6]);
    assert!((p.iter().sum::<f64>() - 6.0).abs() < 1e-12);
}
