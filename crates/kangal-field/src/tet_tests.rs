// SPDX-License-Identifier: AGPL-3.0-or-later
//! The integration points and the geometry of a tetrahedron.

use super::*;

/// `∫ L0^i L1^j L2^k L3^m / V` is `3! i! j! k! m! / (i+j+k+m+3)!`.
fn exact(p: [i32; 4]) -> f64 {
    let fact = |n: i32| (1..=n).map(f64::from).product::<f64>();
    6.0 * p.iter().map(|n| fact(*n)).product::<f64>() / fact(p.iter().sum::<i32>() + 3)
}

fn check(rule: &[(Bary, f64)], degree: i32) {
    for i in 0..=degree {
        for j in 0..=degree - i {
            for k in 0..=degree - i - j {
                let p = [i, j, k, degree - i - j - k];
                let of = |l: &Bary| -> f64 { (0..4).map(|a| l[a].powi(p[a])).product() };
                let sum: f64 = rule.iter().map(|(l, w)| w * of(l)).sum();
                assert!((sum - exact(p)).abs() < 1e-14, "{p:?}: {sum}");
            }
        }
    }
}

#[test]
fn the_rules_are_exact_to_their_degree() {
    check(&DEGREE_1, 1);
    (1..=2).for_each(|d| check(&DEGREE_2, d));
    (1..=5).for_each(|d| check(&DEGREE_5, d));
}

fn curved() -> Tet {
    let mut mesh = crate::generate::box_tet4(&[0.0, 2.0], &[0.0, 1.0], &[0.0, 3.0]).to_tet10();
    mesh.map_nodes(|[x, y, z]| [x + 0.1 * y * y, y + 0.05 * x * z, z]);
    Tet::of(&mesh, 0)
}

#[test]
fn the_faces_of_a_curved_element_are_closed() {
    let tet = curved();
    assert!(!tet.is_straight());
    let mut sum = [0.0; 3];
    for face in 0..4 {
        for (at, w) in TRIANGLE {
            add(&mut sum, w, tet.area(face, &on_face(face, at)));
        }
    }
    assert!(norm(sum) < 1e-13, "{sum:?}");
}

#[test]
fn the_gradient_of_the_place_is_one() {
    let tet = curved();
    let p = tet.at(&[0.1, 0.2, 0.3, 0.4]).expect("a good element");
    for k in 0..3 {
        let mut g = [0.0; 3];
        for (x, d) in tet.x.iter().zip(p.gradient) {
            add(&mut g, x[k], d);
        }
        g[k] -= 1.0;
        assert!(norm(g) < 1e-12);
    }
}
