// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use std::f64::consts::{PI, TAU};

/// A sphere of `radius` with `around` × `up` fields: 2·around·(up − 1)
/// triangles.
fn sphere(radius: f64, around: u32, up: u32) -> MeshBody {
    let mut m = MeshBody::default();
    m.positions.push(DVec3::Z * radius);
    for k in 1..up {
        let (s, c) = (PI * f64::from(k) / f64::from(up)).sin_cos();
        for i in 0..around {
            let (y, x) = (TAU * f64::from(i) / f64::from(around)).sin_cos();
            m.positions.push(DVec3::new(s * x, s * y, c) * radius);
        }
    }
    m.positions.push(-DVec3::Z * radius);
    let last = m.positions.len() as u32 - 1;
    let at = |k: u32, i: u32| 1 + (k - 1) * around + i % around;
    for i in 0..around {
        m.triangles.push([0, at(1, i), at(1, i + 1)]);
        m.triangles.push([last, at(up - 1, i + 1), at(up - 1, i)]);
        for k in 1..up - 1 {
            let [a, b, c, d] = [at(k, i), at(k + 1, i), at(k + 1, i + 1), at(k, i + 1)];
            m.triangles.push([a, b, c]);
            m.triangles.push([a, c, d]);
        }
    }
    m
}

/// A flat square of side 10 in `n` × `n` fields.
fn square(n: u32) -> MeshBody {
    let step = 10.0 / f64::from(n);
    let row = |j: u32| (0..=n).map(move |i| DVec3::new(f64::from(i), f64::from(j), 0.0) * step);
    let positions = (0..=n).flat_map(row).collect();
    let mut triangles = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            triangles.push([a, a + 1, a + n + 2]);
            triangles.push([a, a + n + 2, a + n + 1]);
        }
    }
    MeshBody {
        positions,
        triangles,
    }
}

#[test]
fn a_sphere_stays_closed_and_round() {
    let fine = sphere(50.0, 24, 21);
    assert_eq!(fine.triangles.len(), 960);
    assert!(fine.topology().is_manifold() && fine.volume() > 0.0);
    let (coarse, _) = contracted(&fine, &[], 200, f64::INFINITY);
    assert_eq!(coarse.triangles.len(), 200);
    assert!(coarse.topology().is_manifold());
    let corners = coarse.positions.len() as i64;
    // Every edge has two triangles.
    assert_eq!(corners - 300 + 200, 2);
    assert!((coarse.volume() / fine.volume() - 1.0).abs() < 0.03);
    for t in &coarse.triangles {
        let c = coarse.corners(t).unwrap();
        for p in [c[0], c[1], c[2], (c[0] + c[1] + c[2]) / 3.0] {
            assert!((47.5..51.5).contains(&p.length()), "{}", p.length());
        }
    }
}

#[test]
fn a_flat_square_needs_its_corners_only() {
    let fine = square(10);
    let (coarse, _, far) = coarser(&fine, &[], 0.01).unwrap();
    assert!(far < 1e-6, "{far}");
    assert!((coarse.area() - 100.0).abs() < 1e-6);
    assert!(coarse.triangles.len() < 20, "{}", coarse.triangles.len());
}

#[test]
fn a_line_between_labels_stays() {
    let fine = square(10);
    // Left of x = 5 and right of it.
    let middle = |t: &[u32; 3]| {
        let c = fine.corners(t).unwrap();
        (c[0].x + c[1].x + c[2].x) / 3.0
    };
    let labels: Vec<u32> = (fine.triangles.iter())
        .map(|t| u32::from(middle(t) > 5.0))
        .collect();
    let (coarse, kept, _) = coarser(&fine, &labels, 0.01).unwrap();
    let left = |label: u32| {
        let of = coarse.triangles.iter().zip(&kept);
        let of = of.filter(|(_, l)| **l == label);
        of.map(|(t, _)| 0.5 * normal(coarse.corners(t).unwrap()).length())
            .sum::<f64>()
    };
    assert!((left(0) - 50.0).abs() < 1e-3 && (left(1) - 50.0).abs() < 1e-3);
}

#[test]
fn what_is_off_is_measured() {
    let fine = sphere(50.0, 96, 80);
    let (coarse, _, far) = coarser(&fine, &[], 1.0).unwrap();
    assert!(far <= 1.0 && far > 0.0);
    assert!(coarse.triangles.len() * 2 < fine.triangles.len());
    // The middles of its own triangles are rounded, by a few 7e-15 at 50.
    assert!(off(&fine, &fine, 1.0) < 1e-13);
    // Nothing to be saved within a hair's breadth.
    assert!(coarser(&fine, &[], 1e-6).is_none());
}
