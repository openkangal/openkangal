// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shapes against differences and against each other.

use super::*;
use crate::tet::{on_face, Tet};
use crate::vec3::{add, cross, dot, sub, V3};
use crate::{Bary, ElementType, TET_EDGES, TET_FACES};

const NODES: [V3; 5] = [
    [0.1, 0.0, 0.0],
    [2.0, 0.3, 0.0],
    [0.2, 1.5, 0.1],
    [0.4, 0.2, 1.8],
    [2.1, 1.9, 1.7],
];
const TETS: [[u32; 4]; 2] = [[2, 0, 1, 3], [1, 4, 2, 3]];
const ALL: EdgeOrder = EdgeOrder::SecondWithGradients;

fn corners(t: usize) -> [V3; 4] {
    TETS[t].map(|v| NODES[v as usize])
}

fn gradients(t: usize) -> [V3; 4] {
    let mut x = [[0.0; 3]; 10];
    x[..4].copy_from_slice(&corners(t));
    let ty = ElementType::Tet4;
    let tet = Tet { ty, x };
    tet.corner_gradients(&[0.25; 4]).expect("a volume").0
}

#[test]
fn unknowns_are_edges_then_faces_then_gradients() {
    for (order, size) in [
        (EdgeOrder::First, 9),
        (EdgeOrder::Second, 9 + 14),
        (ALL, 9 + 14 + 9),
    ] {
        let s = EdgeSpace::new(&TETS, order);
        assert_eq!(s.edges.len(), 9);
        assert_eq!(s.size(), size);
        let mut seen = vec![false; size];
        for t in 0..2 {
            s.of_tet(t)[..order.count()]
                .iter()
                .for_each(|i| seen[*i] = true);
        }
        assert!(seen.iter().all(|s| *s));
        assert_eq!(s.edge(3, 2), s.edge(2, 3));
        assert_eq!(s.edge(0, 4), None);
        assert!(s.of_face([0, 4, 1]).is_none());
    }
}

/// Only the function of an edge has a value along it; the gradient has none
/// on the whole.
#[test]
fn an_edge_has_its_own_function() {
    let (g, p) = (gradients(0), corners(0));
    for (k, &(a, b)) in TET_EDGES.iter().enumerate() {
        let along = sub(p[b], p[a]);
        let mut whole = [0.0; MOST];
        for s in [0.3, 0.7] {
            let mut l = [0.0; 4];
            (l[a], l[b]) = (1.0 - s, s);
            let f = edge_functions(ALL, &TETS[0], &g, &l);
            for (w, v) in whole.iter_mut().zip(f.value) {
                *w += 0.5 * dot(v, along);
            }
        }
        for (i, w) in whole.iter().enumerate() {
            let wanted = match i == k {
                true if TETS[0][a] < TETS[0][b] => 1.0,
                true => -1.0,
                false => 0.0,
            };
            assert!((w - wanted).abs() < 1e-12, "{k} {i} {w}");
        }
    }
}

#[test]
fn the_curls_are_those_of_the_values() {
    let g = gradients(0);
    let first = [0.31, 0.22, 0.17, 0.3];
    let d = 1e-5;
    let at = |axis: usize, step: f64| {
        let l: Bary = std::array::from_fn(|i| first[i] + step * g[i][axis]);
        edge_functions(ALL, &TETS[0], &g, &l).value
    };
    let slope = |i: usize, of: usize, along: usize| {
        (at(along, d)[i][of] - at(along, -d)[i][of]) / (2.0 * d)
    };
    let curl = edge_functions(ALL, &TETS[0], &g, &first).curl;
    for (i, c) in curl.iter().enumerate() {
        let own = [
            slope(i, 2, 1) - slope(i, 1, 2),
            slope(i, 0, 2) - slope(i, 2, 0),
            slope(i, 1, 0) - slope(i, 0, 1),
        ];
        for k in 0..3 {
            assert!((own[k] - c[k]).abs() < 1e-8, "{i}: {own:?} {c:?}");
        }
    }
}

/// On every face the functions of the element are those of the triangle, and
/// the ones that are not of the face vanish along it.
#[test]
fn a_face_sees_the_same_from_both_sides() {
    let space = EdgeSpace::new(&TETS, ALL);
    let place = [0.2, 0.5, 0.3];
    for t in 0..2 {
        let g = gradients(t);
        for (k, f) in TET_FACES.into_iter().enumerate() {
            let nodes = f.map(|i| TETS[t][i]);
            let flat = FlatTriangle::of(f.map(|i| corners(t)[i])).unwrap();
            let on = triangle_functions(ALL, nodes, &flat, &place);
            let ids = space.of_face(nodes).unwrap();
            let own = edge_functions(ALL, &TETS[t], &g, &on_face(k, place));
            for (i, id) in space.of_tet(t).into_iter().enumerate() {
                let mut v = own.value[i];
                let square = dot(v, flat.normal);
                add(&mut v, -square, flat.normal);
                let turned = dot(own.curl[i], flat.normal);
                let (wanted, curl) = match ids.iter().position(|j| *j == id) {
                    Some(j) => (on.value[j], on.curl[j]),
                    None => ([0.0; 3], 0.0),
                };
                for (v, w) in v.iter().zip(wanted) {
                    assert!((v - w).abs() < 1e-12, "{t} {k} {i}");
                }
                assert!((turned - curl).abs() < 1e-12, "{t} {k} {i}");
            }
        }
    }
}

/// The gradient of `φ = 2x - y + 3z + xy` has the parts the space says.
#[test]
fn the_gradient_of_a_potential_is_in_the_space() {
    let of = |p: V3| 2.0 * p[0] - p[1] + 3.0 * p[2] + p[0] * p[1];
    let slope = |p: V3| [2.0 + p[1], -1.0 + p[0], 3.0];
    let space = EdgeSpace::new(&TETS, ALL);
    // `φ` along an edge: linear and `4 (middle - mean of the ends) λa λb`.
    let part = |q: Potential| match q {
        Potential::Node(n) => of(NODES[n as usize]),
        Potential::Edge(e) => {
            let [a, b] = space.edges[e as usize].map(|v| NODES[v as usize]);
            let middle = [0, 1, 2].map(|k| 0.5 * (a[k] + b[k]));
            4.0 * (of(middle) - 0.5 * (of(a) + of(b)))
        }
    };
    let x: Vec<f64> = (0..space.size())
        .map(|i| {
            let all = space.of_gradient(i).into_iter().flatten();
            all.map(|(q, factor)| factor * part(q)).sum()
        })
        .collect();
    let l = [0.1, 0.4, 0.3, 0.2];
    for t in 0..2 {
        let f = edge_functions(ALL, &TETS[t], &gradients(t), &l);
        let (mut e, mut p) = ([0.0; 3], [0.0; 3]);
        for (i, id) in space.of_tet(t).into_iter().enumerate() {
            add(&mut e, x[id], f.value[i]);
        }
        for (l, c) in l.iter().zip(corners(t)) {
            add(&mut p, *l, c);
        }
        for (e, w) in e.iter().zip(slope(p)) {
            assert!((e - w).abs() < 1e-12, "{e} {w}");
        }
    }
}

#[test]
fn the_gradients_of_a_triangle_tell_its_corners_apart() {
    let p = [[1.0, 0.0, 2.0], [4.0, 1.0, 2.5], [0.0, 3.0, 1.0]];
    let f = FlatTriangle::of(p).unwrap();
    for i in 0..3 {
        for j in 0..3 {
            let along = dot(f.gradient[i], sub(p[j], p[(i + 1) % 3]));
            let wanted = if i == j { 1.0 } else { 0.0 };
            assert!((along - wanted).abs() < 1e-12);
        }
        assert!(dot(f.gradient[i], f.normal).abs() < 1e-14);
    }
    let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
    assert!(dot(n, f.normal) > 0.0);
    assert_eq!(FlatTriangle::of([p[0], p[0], p[1]]), None);
}
