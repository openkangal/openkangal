// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shape functions, points and geometry of every shape of element.

use super::*;
use crate::vec3::{add, dot, norm, sub, V3};
use crate::TET_FACES;

/// A place inside, away from everything even.
fn inside(ty: ElementType) -> Local {
    match ty.linear() {
        ElementType::Hex8 => [0.31, -0.42, 0.17],
        ElementType::Wedge6 => [0.21, 0.33, -0.37],
        ElementType::Pyramid5 => [0.23, -0.31, 0.35],
        _ => [0.21, 0.33, 0.17],
    }
}

/// The element of the local coordinates, pushed out of shape; with middle
/// nodes its edges are bent.
fn bent(ty: ElementType) -> Solid {
    let nodes = (0..ty.node_count()).map(|n| {
        let [r, s, t] = node_place(ty, n);
        [
            2.0 * r + 0.2 * s * t + 0.1 * s * s,
            1.5 * s - 0.15 * r * t + 0.1 * r * r,
            t + 0.3 * r + 0.12 * r * s - 0.1 * s * s,
        ]
    });
    Solid::new(ty, nodes)
}

#[test]
fn each_function_is_one_at_its_node_and_none_at_the_others() {
    for ty in ElementType::ALL {
        for node in 0..ty.node_count() {
            let n = functions(ty, node_place(ty, node)).n;
            for (other, value) in n.iter().enumerate() {
                let want = f64::from(u8::from(other == node));
                assert!((value - want).abs() < 1e-11, "{ty:?} {node} {other}");
            }
        }
    }
}

#[test]
fn slopes_are_those_of_the_values() {
    for ty in ElementType::ALL {
        let p = inside(ty);
        let f = functions(ty, p);
        assert!((f.n.iter().sum::<f64>() - 1.0).abs() < 1e-14, "{ty:?}");
        for k in 0..3 {
            let moved = |by: f64| {
                let mut p = p;
                p[k] += by;
                functions(ty, p).n
            };
            let (up, down) = (moved(1e-6), moved(-1e-6));
            for (node, slope) in f.slopes.iter().enumerate() {
                let want = (up[node] - down[node]) / 2e-6;
                assert!((slope[k] - want).abs() < 1e-8, "{ty:?} {node} {k}");
            }
        }
    }
}

/// What a displacement can be: every function of the first degree, and with
/// middle nodes every one of the second.
#[test]
fn the_functions_hold_their_whole_degree() {
    let first: [fn(Local) -> f64; 3] = [|p| p[0], |p| p[1], |p| p[2]];
    let second: [fn(Local) -> f64; 6] = [
        |p| p[0] * p[0],
        |p| p[1] * p[1],
        |p| p[2] * p[2],
        |p| p[0] * p[1],
        |p| p[1] * p[2],
        |p| p[2] * p[0],
    ];
    for ty in ElementType::ALL {
        let more: &[_] = if ty.is_parabolic() { &second } else { &[] };
        let n = functions(ty, inside(ty)).n;
        for f in first.iter().chain(more) {
            let nodes = 0..ty.node_count();
            let sum: f64 = nodes.map(|a| n[a] * f(node_place(ty, a))).sum();
            assert!((sum - f(inside(ty))).abs() < 1e-14, "{ty:?}");
        }
    }
}

#[test]
fn faces_of_tetrahedra_are_those_of_the_table() {
    for (own, table) in ElementType::Tet10.faces().iter().zip(TET_FACES) {
        assert_eq!(*own, table);
    }
    assert_eq!(
        ElementType::Tet10.middle(2, 3),
        Some(crate::edge_node(3, 2))
    );
    assert_eq!(ElementType::Hex8.middle(0, 1), None);
    assert_eq!(ElementType::Hex20.middle(0, 6), None);
}

/// The faces close round the element, and nodes away from a face have no part
/// in what acts on it.
#[test]
fn bent_faces_close_and_know_their_nodes() {
    for ty in ElementType::ALL {
        let solid = bent(ty);
        let mut sum = [0.0; 3];
        for face in 0..ty.faces().len() {
            let own = ty.face_nodes(face);
            for p in solid.face_points(face) {
                add(&mut sum, 1.0, p.area);
                for (node, n) in p.n.iter().enumerate() {
                    assert!(own.contains(&node) || n.abs() < 1e-14, "{ty:?} {node}");
                }
            }
        }
        assert!(norm(sum) < 1e-13, "{ty:?}: {sum:?}");
    }
}

/// The volume as the integral of `x · n / 3` over the faces (the divergence
/// theorem) and by the points inside.
#[test]
fn the_volume_of_a_bent_element_is_that_of_its_faces() {
    for ty in ElementType::ALL {
        let solid = bent(ty);
        let faces = (0..ty.faces().len()).flat_map(|f| solid.face_points(f));
        let want: f64 = faces.map(|p| dot(p.place, p.area) / 3.0).sum();
        assert!(want > 0.0, "{ty:?}");
        assert!((solid.volume() / want - 1.0).abs() < 1e-13, "{ty:?}");
        let points = solid.volume_points().into_iter();
        let sum: f64 = points.map(|p| p.1).sum();
        assert!((sum / want - 1.0).abs() < 1e-3, "{ty:?}");
    }
}

#[test]
fn local_volumes_are_those_of_the_shapes() {
    for ty in ElementType::ALL {
        let want = match ty.linear() {
            ElementType::Hex8 => 8.0,
            ElementType::Wedge6 => 1.0,
            ElementType::Pyramid5 => 4.0 / 3.0,
            _ => 1.0 / 6.0,
        };
        for rule in [stiffness_rule(ty), product_rule(ty)] {
            let sum: f64 = rule.iter().map(|p| p.1).sum();
            assert!((sum - want).abs() < 1e-14, "{ty:?}: {sum}");
            assert!(rule.iter().all(|p| holds(ty, p.0, 0.0)), "{ty:?}");
        }
    }
}

#[test]
fn the_gradient_of_the_place_is_one() {
    for ty in ElementType::ALL {
        let solid = bent(ty);
        let p = solid.at(inside(ty)).expect("a good element");
        for k in 0..3 {
            let mut g = [0.0; 3];
            for (x, d) in solid.x.iter().zip(p.gradient) {
                add(&mut g, x[k], d);
            }
            g[k] -= 1.0;
            assert!(norm(g) < 1e-12, "{ty:?}");
        }
    }
}

#[test]
fn a_place_is_found_again() {
    for ty in ElementType::ALL {
        let solid = bent(ty);
        let nodes = (0..ty.node_count()).map(|n| node_place(ty, n));
        for p in nodes.chain([inside(ty), centre(ty)]) {
            let at = solid.find(solid.place(p)).expect("a place inside");
            assert!(holds(ty, at, 1e-7), "{ty:?} {p:?}");
            assert!(norm(sub(solid.place(at), solid.place(p))) < 1e-9);
        }
        let out: V3 = [9.0, 9.0, 9.0];
        assert!(solid.find(out).is_none_or(|at| !holds(ty, at, 1e-9)));
    }
}

/// Of a dome the nearest point to one above its middle is the middle, and to
/// one below a corner the corner.
#[test]
fn the_nearest_point_of_a_bent_face() {
    let up = |x: f64, y: f64| [x, y, 0.2 * (2.0 - x * x - y * y)];
    let corners = [up(-1.0, -1.0), up(1.0, -1.0), up(1.0, 1.0), up(-1.0, 1.0)];
    let middles = [up(0.0, -1.0), up(1.0, 0.0), up(0.0, 1.0), up(-1.0, 0.0)];
    let face = QuadFace::bent(corners, middles);
    let ([u, v], d) = face.nearest([0.0, 0.0, 3.0]);
    assert!(u.abs() < 1e-7 && v.abs() < 1e-7 && (d - 2.6).abs() < 1e-12);
    let (at, d) = face.nearest([2.0, 2.0, -1.0]);
    assert!(at.iter().all(|c| (c - 1.0).abs() < 1e-12), "{at:?}");
    assert!((d - 3f64.sqrt()).abs() < 1e-12);
    let b = face.bounds();
    assert!(b.contains([0.0, 0.0, 0.4], 1e-12));
}
