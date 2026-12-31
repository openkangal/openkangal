// SPDX-License-Identifier: AGPL-3.0-or-later
//! The matrices of a bar with a point linked to each end. Design:
//! `docs/design/condensed-parts.md`.

use super::test_parts::{block, SOFT};
use super::*;
use crate::Problem;
use kangal_linsolve::{never, Csr};

const LONG: f64 = 10.0;
const DENSITY: f64 = 0.5;

fn bar() -> Model {
    let mesh = block([0.0, -1.0, -1.0], [LONG, 1.0, 1.0], [10, 2, 2], true);
    let mut model = Model::default();
    model.body("Bar", mesh, Problem::new(SOFT));
    for (x, set, kind) in [
        (0.0, "x0", LinkKind::Rigid),
        (LONG, "x1", LinkKind::Spreading),
    ] {
        let point = model.point(Point::new(set, [x, 0.5, 0.0]));
        model.links.push(Link {
            name: set.into(),
            point,
            face: FaceRef::new(0, set),
            kind,
            zone: None,
        });
    }
    model
}

fn times(a: &Csr, x: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; a.nrows];
    a.matvec(x, &mut out);
    out
}

#[test]
fn motions_as_one_piece_give_no_force_and_take_the_points_along() {
    let of = bar().matrices(&[DENSITY], &never).unwrap();
    assert!((of.total - DENSITY * 4.0 * LONG).abs() < 1e-9);
    let stiff = of.stiffness.diagonal();
    let most = stiff.iter().copied().fold(0.0, f64::max);
    for (k, q) in of.rigid.iter().enumerate() {
        let force = times(&of.stiffness, q);
        assert!(force.iter().all(|f| f.abs() < 1e-8 * most * LONG), "{k}");
        let points = times(&of.points, q);
        for (p, x) in [0.0, LONG].into_iter().enumerate() {
            let arm = [x - of.about[0], 0.5 - of.about[1], -of.about[2]];
            let mut want = [0.0; 6];
            want[k] = 1.0;
            if k >= 3 {
                let axis = [0, 1, 2].map(|i| f64::from(u8::from(i == k - 3)));
                want[..3].copy_from_slice(&vec3::cross(axis, arm));
            }
            for (got, want) in points[6 * p..6 * p + 6].iter().zip(want) {
                assert!((got - want).abs() < 1e-9, "{k}: {got} for {want}");
            }
        }
        // Its mass feels them as a whole.
        if k < 3 {
            let felt: f64 = times(&of.mass, q).iter().zip(q).map(|(a, b)| a * b).sum();
            assert!((felt / of.total - 1.0).abs() < 1e-9);
        }
    }
}

/// Under an even pull `N` a bar that turns by a small slope gets stiffer by
/// `N L` times the square of the slope.
#[test]
fn a_pull_makes_a_turned_bar_stiffer() {
    let model = bar();
    let of = model.matrices(&[DENSITY], &never).unwrap();
    let pull = 3.0;
    let strain = pull / (SOFT.e * 4.0);
    let rest: Vec<f64> = (of.nodes.iter())
        .flat_map(|p| {
            [
                strain * p[0],
                -SOFT.nu * strain * p[1],
                -SOFT.nu * strain * p[2],
            ]
        })
        .collect();
    let across = |k: usize| -> Vec<f64> {
        let nodes = of.nodes.iter();
        nodes
            .flat_map(|p| [0, 1, 2].map(|i| if i == k { p[0] } else { 0.0 }))
            .collect()
    };
    let ways = [across(1), across(2)];
    let got = model.pulled(&of, &rest, &ways, &never).unwrap();
    for (got, want) in got.iter().zip([pull * LONG, 0.0, 0.0, pull * LONG]) {
        assert!((got - want).abs() < 1e-8, "{got} for {want}");
    }
}
