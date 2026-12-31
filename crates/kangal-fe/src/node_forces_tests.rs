// SPDX-License-Identifier: AGPL-3.0-or-later
//! Forces of single elements: in balance whatever the mesh, and right through
//! a cut. The numbers of the beams were worked out apart from this code.

use super::*;
use crate::conditions::{body_force, PerElement, NEWTON};
use crate::{solve, Load, Problem};
use kangal_field::generate::{box_tet4, linspace};

const STEEL: Material = Material {
    e: 210_000.0,
    nu: 0.3,
};

/// A beam of 100 x 10 x 10 held at x = 0, six cells long.
fn beam() -> (Mesh, Problem) {
    let one = [0.0, 10.0];
    let mesh = box_tet4(&linspace(0.0, 100.0, 6), &one, &one).to_tet10();
    let mut problem = Problem::new(STEEL);
    problem.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    (mesh, problem)
}

/// The front on what is behind the plane x = `at`: force, and moment about
/// the middle of the section, from the crossed elements alone.
fn stepped(mesh: &Mesh, u: &[f64], free: &[f64], at: f64) -> [V3; 2] {
    let mut out = [[0.0; 3]; 2];
    let own = NodeForces::new(mesh, &STEEL, free, u).unwrap();
    for (e, _, conn) in mesh.elements() {
        let behind = |n: &u32| mesh.nodes[*n as usize][0] < at;
        if conn.iter().all(behind) || !conn.iter().any(behind) {
            continue;
        }
        let forces = own.of(e).unwrap();
        for (n, f) in conn.iter().zip(forces).filter(|(n, _)| behind(n)) {
            let x = mesh.nodes[*n as usize];
            let turn = cross([x[0] - at, x[1] - 5.0, x[2] - 5.0], f);
            for i in 0..3 {
                out[0][i] -= f[i];
                out[1][i] -= turn[i];
            }
        }
    }
    out
}

/// Pulled by (200, 0, -50) N at its end, cut at x = 37: the same force, and
/// 50 N times 63 mm, on a mesh whose averaged stress misses it by 2 %.
#[test]
fn a_cut_of_a_beam_is_in_balance_on_a_coarse_mesh() {
    let (mesh, mut problem) = beam();
    let end = &mesh.node_sets["x1"];
    let force = [200.0, 0.0, -50.0].map(|f| f / end.len() as f64);
    (problem.loads).extend(end.iter().map(|&node| Load::Nodal { node, force }));
    let u = solve(&mesh, &problem).unwrap().displacement;
    let [f, m] = stepped(&mesh, &u, &[], 37.0);
    for (found, wanted) in f.iter().zip([200.0, 0.0, -50.0]) {
        assert!((found - wanted).abs() < 1e-5, "{f:?}");
    }
    for (found, wanted) in m.iter().zip([0.0, 3150.0, 0.0]) {
        assert!((found - wanted).abs() < 1e-3, "{m:?}");
    }
}

/// 0.01 N/mm³ down: the crossed elements alone give the staircase
/// -63.8889 N and 1987.963 N·mm at x = 37, with what lies between it and the
/// plane -63 N and 1984.5 N·mm.
#[test]
fn a_weight_is_told_at_the_plane_and_not_at_the_nodes() {
    let (mesh, mut problem) = beam();
    let density = PerElement::One(1.0 / NEWTON);
    let weight = body_force(&mesh, density, |_| [0.0, 0.0, -0.01]).unwrap();
    problem.loads = weight.to_loads();
    let u = solve(&mesh, &problem).unwrap().displacement;
    for (at, stair, wanted) in [
        (37.0, [-63.8889, 1987.963], [-63.0, 1984.5]),
        (45.0, [-52.7778, 1513.889], [-55.0, 1512.5]),
        (60.0, [-36.1111, 796.296], [-40.0, 800.0]),
    ] {
        let [mut f, mut m] = stepped(&mesh, &u, &[], at);
        assert!((f[2] - stair[0]).abs() < 1e-3, "{at}: {f:?}");
        assert!((m[1] - stair[1]).abs() < 1e-2, "{at}: {m:?}");
        for e in 0..mesh.blocks[0].len() {
            let conn = mesh.blocks[0].element(e);
            let height = |n: &u32| mesh.nodes[*n as usize][0] - at;
            if conn.iter().all(|n| height(n) < 0.0) || conn.iter().all(|n| height(n) >= 0.0) {
                continue;
            }
            let heights = [0, 1, 2, 3].map(|k| height(&conn[k]));
            let own = spread(&mesh, e, &heights, &|_| [0.0, 0.0, -0.01]).unwrap();
            for (n, p) in conn.iter().zip(&own.at_nodes).filter(|n| height(n.0) < 0.0) {
                f[2] += p[2];
                // The moment about y: z px - x pz.
                m[1] -= height(n) * p[2];
            }
            f[2] -= own.behind[0][2];
            m[1] -= own.behind[1][1] + at * own.behind[0][2];
        }
        assert!((f[2] - wanted[0]).abs() < 1e-5, "{at}: {f:?}");
        assert!((m[1] - wanted[1]).abs() < 1e-3, "{at}: {m:?}");
    }
}

/// A free part that is evenly warmer is not strained, and its nodes do
/// nothing to it.
#[test]
fn warmth_without_stress_needs_no_forces() {
    let (mesh, _) = beam();
    let grown = 1e-3;
    let u: Vec<f64> = mesh.nodes.iter().flatten().map(|x| grown * x).collect();
    let free = vec![grown; mesh.nodes.len()];
    let own = NodeForces::new(&mesh, &STEEL, &free, &u).unwrap();
    for e in 0..mesh.element_count() {
        for f in own.of(e).unwrap() {
            assert!(f.iter().all(|v| v.abs() < 1e-6), "{f:?}");
        }
    }
}

/// The volumes behind planes that leave one, two and three corners there.
#[test]
fn what_is_behind_a_plane_has_the_right_volume() {
    let volume = |heights: [f64; 4]| -> f64 {
        let of = |t: &[V3; 4]| {
            let [a, b, c] = [1, 2, 3].map(|k| -> V3 { std::array::from_fn(|i| t[k][i] - t[0][i]) });
            dot(cross(a, b), c).abs()
        };
        below(heights).iter().map(of).sum()
    };
    assert_eq!(volume([1.0; 4]), 0.0);
    assert_eq!(volume([-1.0; 4]), 1.0);
    // Half way along the edges of one corner: an eighth.
    assert!((volume([-1.0, 1.0, 1.0, 1.0]) - 0.125).abs() < 1e-12);
    assert!((volume([-1.0, -1.0, 1.0, 1.0]) - 0.5).abs() < 1e-12);
    assert!((volume([1.0, -1.0, -1.0, -1.0]) - 0.875).abs() < 1e-12);
}

/// The parts of every shape fill it, and a plane through the middle of a brick
/// halves it.
#[test]
fn the_tetrahedra_of_a_shape_fill_it() {
    let shapes = [
        (ElementType::Hex8, 8.0),
        (ElementType::Wedge6, 1.0),
        (ElementType::Pyramid5, 4.0 / 3.0),
        (ElementType::Tet4, 1.0 / 6.0),
    ];
    for (ty, wanted) in shapes {
        let of = |t: &[usize; 4]| {
            let c = t.map(|c| solid::corners(ty)[c]);
            let [a, b, c] = [1, 2, 3].map(|k| -> V3 { std::array::from_fn(|i| c[k][i] - c[0][i]) });
            dot(cross(a, b), c).abs() / 6.0
        };
        let volume: f64 = tets_of(ty).iter().map(of).sum();
        assert!((volume - wanted).abs() < 1e-12, "{ty:?}: {volume}");
    }
    let nodes: Vec<V3> = solid::corners(ElementType::Hex8).to_vec();
    let heights: Vec<f64> = nodes.iter().map(|x| x[0] + 0.5 * x[1]).collect();
    let mesh = Mesh {
        nodes,
        blocks: vec![kangal_field::ElementBlock {
            ty: ElementType::Hex8,
            conn: (0..8).collect(),
        }],
        ..Mesh::default()
    };
    let own = spread(&mesh, 0, &heights, &|_| [0.0, 0.0, 1.0]).unwrap();
    assert!((own.behind[0][2] - 4.0).abs() < 1e-12, "{own:?}");
    let all: f64 = own.at_nodes.iter().map(|f| f[2]).sum();
    assert!((all - 8.0).abs() < 1e-12, "{own:?}");
}
