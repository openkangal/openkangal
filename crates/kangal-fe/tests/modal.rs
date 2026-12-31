// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mass matrix and the modes against closed forms
//! (docs/design/simulation-core.md, "Modes").

use kangal_fe::*;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;
use kangal_linsolve::SolveError;
use std::f64::consts::{FRAC_PI_2, TAU};

/// N, mm, t.
const STEEL: Material = Material {
    e: 200_000.0,
    nu: 0.266,
};
const DENSITY: f64 = 7.86e-9;

fn bar(l: f64, b: f64, h: f64, cells: [usize; 3]) -> Mesh {
    box_tet4(
        &linspace(0.0, l, cells[0]),
        &linspace(0.0, b, cells[1]),
        &linspace(0.0, h, cells[2]),
    )
    .to_tet10()
}

fn hz(m: &Modes) -> Vec<f64> {
    m.modes.iter().map(|v| v.omega2.sqrt() / TAU).collect()
}

/// Euler-Bernoulli: the frequency of the root `beta_l` of a bar of length `l`
/// and thickness `h`.
fn beam(beta_l: f64, l: f64, h: f64) -> f64 {
    let gyration = h / 12f64.sqrt();
    beta_l * beta_l / (l * l) * gyration * (STEEL.e / DENSITY).sqrt() / TAU
}

/// The element matrices add up to the volume: exactly for straight sides
/// (every row of a linear one a quarter of it), and to the volume of the
/// element as it is mapped for curved ones.
#[test]
fn the_mass_of_the_elements_adds_up() {
    let grid = [0.0, 1.0, 2.5];
    let straight = box_tet4(&grid, &grid, &grid);
    let parabolic = straight.to_tet10();
    let mut curved = parabolic.clone();
    curved.map_nodes(|p| {
        let (r, a) = (3.0 + p[0], p[1] / 2.5 * FRAC_PI_2);
        [r * a.cos(), r * a.sin(), p[2]]
    });
    let quarter_ring = FRAC_PI_2 / 2.0 * (5.5f64.powi(2) - 9.0) * 2.5;
    for (mesh, volume, tolerance) in [
        (&straight, 2.5f64.powi(3), 1e-13),
        (&parabolic, 2.5f64.powi(3), 1e-13),
        // Parabolas instead of arcs of 36 and 54 degrees.
        (&curved, quarter_ring, 2e-3),
    ] {
        let mut sum = 0.0;
        for e in 0..mesh.element_count() {
            let m = element_mass(mesh, e).unwrap();
            let n = mesh.blocks[0].ty.node_count();
            for a in 0..n {
                assert!(m[a * n + a] > 0.0);
                for b in 0..n {
                    assert!((m[a * n + b] - m[b * n + a]).abs() < 1e-15);
                }
            }
            if n == 4 {
                let c = mesh.blocks[0].element(e);
                let v = mesh.tet_volume([c[0], c[1], c[2], c[3]]);
                assert!((m[0] - v / 10.0).abs() < 1e-14 && (m[1] - v / 20.0).abs() < 1e-14);
            }
            sum += m.iter().sum::<f64>();
        }
        assert!((sum / volume - 1.0).abs() < tolerance, "{sum} {volume}");
    }
}

/// A square bar 20 times as long as thick, floating: no rigid motion in the
/// list, and each bending mode twice. Reference: Euler-Bernoulli, which is
/// too high by the shear and the turning of the sections: about 1 % for the
/// first mode and 2.5 % for the second.
#[test]
fn a_free_square_bar_has_its_bending_modes_in_pairs() {
    let mesh = bar(100.0, 5.0, 5.0, [20, 2, 2]);
    let problem = Problem::new(STEEL);
    let out = modes(&mesh, &problem, DENSITY, 4, &SolveOptions::default()).unwrap();
    let f = hz(&out);
    println!("free bar {f:?}");
    assert!((out.mass / (2500.0 * DENSITY) - 1.0).abs() < 1e-12);
    for (pair, root, below) in [(0, 4.730041, 0.02), (2, 7.853205, 0.045)] {
        let want = beam(root, 100.0, 5.0);
        for got in &f[pair..pair + 2] {
            assert!(
                *got < 1.002 * want && *got > (1.0 - below) * want,
                "{f:?} {want}"
            );
        }
        assert!((f[pair] / f[pair + 1] - 1.0).abs() < 0.005, "{f:?}");
    }
    // Vibration of a free part moves no mass as a whole.
    let moved = out.modes.iter().flat_map(|m| m.participation);
    assert!(moved.fold(0.0, f64::max) < 1e-9);
}

/// The same bar held at one end: pairs again, and 61.3 % of the mass in the
/// first mode of a cantilever, however the pair is turned.
#[test]
fn a_held_square_bar_has_pairs_and_participation() {
    let mesh = bar(100.0, 5.0, 5.0, [20, 2, 2]);
    let mut p = Problem::new(STEEL);
    p.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    let out = modes(&mesh, &p, DENSITY, 2, &SolveOptions::default()).unwrap();
    let f = hz(&out);
    let want = beam(1.875104, 100.0, 5.0);
    println!("held bar {f:?}, beam {want}");
    assert!(f.iter().all(|f| (f / want - 1.0).abs() < 0.015));
    let along = |i: usize| out.modes.iter().map(|m| m.participation[i]).sum::<f64>();
    assert!(along(0) < 1e-4);
    assert!((along(1) - 0.613).abs() < 0.01 && (along(2) - 0.613).abs() < 0.01);
}

/// The iteration gives the modes of the factorisation, floating and on a
/// slider with its own axes.
#[test]
fn the_iteration_gives_the_same_modes() {
    let mesh = bar(80.0, 10.0, 3.0, [10, 2, 1]);
    let floating = Problem::new(STEEL);
    let mut sliding = Problem::new(STEEL);
    sliding.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    for &n in &mesh.node_sets["x1"] {
        sliding.slides.push((n, [0.0, 0.6, 0.8]));
    }
    for p in [floating, sliding] {
        let direct = modes(&mesh, &p, DENSITY, 5, &SolveOptions::default()).unwrap();
        let options = SolveOptions {
            direct_corner_nodes: 0,
            ..SolveOptions::default()
        };
        let iterative = modes(&mesh, &p, DENSITY, 5, &options).unwrap();
        for (a, b) in hz(&direct).iter().zip(hz(&iterative)) {
            assert!((a / b - 1.0).abs() < 1e-6, "{a} {b}");
        }
        // The slider holds: nothing moves along its normal.
        if let Some((n, normal)) = p.slides.last() {
            let at = 3 * *n as usize;
            let u = &direct.modes[0].shape[at..at + 3];
            let along: f64 = u.iter().zip(normal).map(|(u, n)| u * n).sum();
            let size = direct.modes[0]
                .shape
                .iter()
                .fold(0.0, |m: f64, x| m.max(x.abs()));
            assert!(along.abs() < 1e-9 * size);
        }
    }
}

/// An end that slides on a wall leaves three motions, which are counted; the
/// bar bends as half of a free one twice as long.
#[test]
fn a_partly_held_part_keeps_its_free_motions_apart() {
    let mesh = bar(100.0, 5.0, 5.0, [20, 2, 2]);
    let mut p = Problem::new(STEEL);
    p.restrain_set(&mesh, "x0", [true, false, false], 0.0)
        .unwrap();
    let out = modes(&mesh, &p, DENSITY, 2, &SolveOptions::default()).unwrap();
    assert_eq!(out.free, 3);
    let (f, want) = (hz(&out), beam(4.730041 / 2.0, 100.0, 5.0));
    assert!(f.iter().all(|f| (f / want - 1.0).abs() < 0.015), "{f:?}");
}

#[test]
fn the_modes_can_be_stopped() {
    let mesh = bar(40.0, 10.0, 10.0, [4, 1, 1]);
    let asked = std::cell::Cell::new(0);
    let stopped = || {
        asked.set(asked.get() + 1);
        asked.get() > 12
    };
    let options = SolveOptions {
        stopped: &stopped,
        ..SolveOptions::default()
    };
    let out = modes(&mesh, &Problem::new(STEEL), DENSITY, 3, &options);
    assert_eq!(out.unwrap_err(), FeError::Solve(SolveError::Stopped));
}
