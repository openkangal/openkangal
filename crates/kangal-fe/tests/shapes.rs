// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whole studies on meshes of bricks, wedges and pyramids against closed forms
//! (docs/design/element-shapes.md, "In the studies").

use kangal_fe::{modes, recover, solve, Material, Problem, Restraint, SolveOptions};
use kangal_field::generate::{box_mixed, linspace, Cell};
use kangal_field::Mesh;

const STEEL: Material = Material { e: 210e3, nu: 0.3 };

/// A grid of `cell` with middle nodes or without, its places given by `at`,
/// with the side sets of its six sides.
fn grid(
    [x, y, z]: [&[f64]; 3],
    parabolic: bool,
    cell: impl Fn([usize; 3]) -> Cell,
    at: impl Fn([f64; 3]) -> [f64; 3],
) -> Mesh {
    let mut mesh = box_mixed(x, y, z, cell);
    let faces = mesh.outer_faces();
    for (name, nodes) in mesh.node_sets.clone() {
        let on = |(e, f): &(u32, u8)| {
            let own = mesh.face_nodes(*e as usize, *f as usize).unwrap();
            own.iter().all(|n| nodes.contains(n))
        };
        let sides = faces.iter().copied().filter(on).collect();
        mesh.side_sets.insert(name, sides);
    }
    if parabolic {
        mesh = mesh.to_parabolic();
    }
    mesh.map_nodes(at);
    mesh
}

fn node_at(mesh: &Mesh, p: [f64; 3]) -> u32 {
    let far = |q: &[f64; 3]| (0..3).map(|k| (q[k] - p[k]).powi(2)).sum::<f64>();
    let place = mesh.nodes.iter().position(|q| far(q) < 1e-12);
    place.expect("a node there") as u32
}

/// A bar of all shapes, slanted inside, pulled at one end: the stress is even.
#[test]
fn an_even_pull_through_every_shape() {
    let kinds = [Cell::Brick, Cell::Wedges, Cell::Joint, Cell::Tets];
    let (long, wide) = (linspace(0.0, 4.0, 4), linspace(0.0, 2.0, 2));
    for parabolic in [false, true] {
        let bowed = |[x, y, z]: [f64; 3]| {
            let bow = x * (4.0 - x) * y * (2.0 - y) * z * (2.0 - z) / 4.0;
            [x + 0.12 * bow, y - 0.1 * bow, z + 0.08 * bow]
        };
        let mut mesh = grid([&long, &wide, &wide], false, |[i, _, _]| kinds[i], bowed);
        if parabolic {
            // Slanted sides, but straight ones: 8 points are exact there.
            mesh = mesh.to_parabolic();
        }
        let mut problem = Problem::new(STEEL);
        for (set, dof) in [("x0", 0), ("y0", 1), ("z0", 2)] {
            let own = [0, 1, 2].map(|k| k == dof);
            problem.restrain_set(&mesh, set, own, 0.0).unwrap();
        }
        let pull = [400.0, 0.0, 0.0];
        problem.force_on_side_set(&mesh, "x1", pull).unwrap();
        let found = solve(&mesh, &problem).unwrap();
        for (p, u) in mesh.nodes.iter().zip(found.displacement.chunks(3)) {
            let strain = 100.0 / STEEL.e;
            let want = [strain * p[0], -0.3 * strain * p[1], -0.3 * strain * p[2]];
            for (u, w) in u.iter().zip(want) {
                assert!(
                    (u - w).abs() < 1e-11,
                    "{parabolic} at {p:?}: {u} is not {w}"
                );
            }
        }
        let stress = recover(&mesh, &problem, &found).unwrap();
        for s in &stress.nodal {
            assert!((s[0] - 100.0).abs() < 1e-7, "{s:?}");
            assert!(s[1..].iter().all(|v| v.abs() < 1e-7), "{s:?}");
        }
    }
}

const LONG: f64 = 100.0;
const WIDE: f64 = 10.0;
const HIGH: f64 = 2.0;

/// A strip of 20 elements, one wide and `layers` high, held at one end
/// against moving along and up.
fn strip(layers: usize, parabolic: bool) -> (Mesh, Problem) {
    let mesh = grid(
        [
            &linspace(0.0, LONG, 20),
            &[0.0, WIDE],
            &linspace(0.0, HIGH, layers),
        ],
        parabolic,
        |_| Cell::Brick,
        |p| p,
    );
    let mut problem = Problem::new(STEEL);
    let along_and_up = [true, false, true];
    (problem.restrain_set(&mesh, "x0", along_and_up, 0.0)).unwrap();
    problem.restraints.push(Restraint {
        node: node_at(&mesh, [0.0; 3]),
        dof: 1,
        value: 0.0,
    });
    (mesh, problem)
}

/// 1 N at the end of the strip. By hand `F L³ / 3 E I` and the shear of a
/// rectangle (Cowper), 0.238168 mm; the held end is a little stiffer.
#[test]
fn a_strip_bends_as_by_hand() {
    for (layers, parabolic, part) in [(1, false, 0.9987), (2, false, 0.9955), (1, true, 0.9830)] {
        let (mesh, mut problem) = strip(layers, parabolic);
        let down = [0.0, 0.0, -1.0];
        problem.force_on_side_set(&mesh, "x1", down).unwrap();
        let found = solve(&mesh, &problem).unwrap();
        let end = 3 * node_at(&mesh, [LONG, 0.0, 0.0]) as usize + 2;
        let over = -found.displacement[end] / 0.238168;
        assert!((over - part).abs() < 2e-3, "{layers} {parabolic}: {over}");
    }
}

/// The first bending of the same strip: `omega = 1.8751² sqrt(E I / m L⁴)`.
#[test]
fn a_strip_swings_as_by_hand() {
    let density = 7.85e-9;
    let stiff = STEEL.e * HIGH * HIGH / 12.0;
    let want = 1.875_104f64.powi(2) * (stiff / (density * LONG.powi(4))).sqrt();
    for parabolic in [false, true] {
        let (mesh, problem) = strip(1, parabolic);
        let found = modes(&mesh, &problem, density, 1, &SolveOptions::default()).unwrap();
        let over = found.modes[0].omega2.sqrt() / want;
        assert!((0.99..1.015).contains(&over), "{parabolic}: {over}");
        assert!((found.mass / (density * LONG * WIDE * HIGH) - 1.0).abs() < 1e-12);
    }
}

/// A quarter of a long tube, 10 and 20 mm, under 100 MPa inside: Lamé. Eight
/// points keep the parabolic brick from locking near a Poisson ratio of 0.5.
#[test]
fn a_thick_tube_widens_as_by_hand() {
    let turn = std::f64::consts::FRAC_PI_2;
    for (nu, want, linear) in [
        (0.3, 0.009_079_365, 0.9919),
        (0.4999, 0.009_523_651, 0.9875),
    ] {
        for (parabolic, part, off) in [(true, 1.0, 1e-3), (false, linear, 3e-3)] {
            let mesh = grid(
                [
                    &linspace(10.0, 20.0, 4),
                    &linspace(0.0, turn, 8),
                    &[0.0, 1.0],
                ],
                parabolic,
                |_| Cell::Brick,
                |[r, a, z]| [r * a.cos(), r * a.sin(), z],
            );
            let mut problem = Problem::new(Material { e: 210e3, nu });
            for (set, dof) in [("y0", 1), ("y1", 0), ("z0", 2), ("z1", 2)] {
                let own = [0, 1, 2].map(|k| k == dof);
                problem.restrain_set(&mesh, set, own, 0.0).unwrap();
            }
            problem.pressure_on_side_set(&mesh, "x0", 100.0).unwrap();
            let found = solve(&mesh, &problem).unwrap();
            let out = found.displacement[3 * node_at(&mesh, [10.0, 0.0, 0.0]) as usize];
            assert!(
                (out / want - part).abs() < off,
                "{nu} {parabolic}: {}",
                out / want
            );
        }
    }
}
