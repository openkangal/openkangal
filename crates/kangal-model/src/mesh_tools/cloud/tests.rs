// SPDX-License-Identifier: AGPL-3.0-or-later
//! A ball and a dome out of noisy points.

use super::*;
use std::f64::consts::PI;

const RADIUS: f64 = 20.0;
const NOISE: f64 = 0.02;

/// Always the same numbers, evenly spread between -1 and 1.
fn dice(seed: &mut u64) -> f64 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*seed >> 33) as f64 / (1u64 << 30) as f64 - 1.0
}

/// 2000 even points of a ball of radius 20 with a scatter of 0.02.
fn ball() -> Vec<DVec3> {
    let mut seed = 7;
    let point = |k: usize| {
        let z = 1.0 - (2 * k + 1) as f64 / 2000.0;
        let a = k as f64 * PI * (3.0 - 5f64.sqrt());
        let r = (1.0 - z * z).sqrt();
        // Even between plus and minus sqrt 3 has a deviation of 1.
        let off = NOISE * 3f64.sqrt() * dice(&mut seed);
        (RADIUS + off) * DVec3::new(r * a.cos(), r * a.sin(), z)
    };
    (0..2000).map(point).collect()
}

fn root(values: impl Iterator<Item = f64>) -> f64 {
    let all: Vec<f64> = values.map(|v| v * v).collect();
    (all.iter().sum::<f64>() / all.len() as f64).sqrt()
}

#[test]
fn every_direction_of_a_ball_points_out() {
    let points = ball();
    let near = Near::new(&points, 2.0);
    let a = normals::around(&points, &near, None);
    for (p, n) in points.iter().zip(&a.normals) {
        assert!(p.normalize().dot(*n) > 0.99);
    }
    let area: f64 = a.areas.iter().sum();
    assert!(
        (area / (4.0 * PI * RADIUS * RADIUS) - 1.0).abs() < 0.05,
        "{area}"
    );
}

#[test]
fn a_ball_of_points_becomes_a_closed_mesh_below_the_noise() {
    let mesh = mesh(&ball(), None).unwrap();
    assert!(mesh.is_closed());
    let off = root(mesh.vertices.iter().map(|p| p.length() - RADIUS));
    assert!(off < 0.5 * NOISE, "{off}");
    let volume = mesh.properties(1.0).volume.unwrap();
    let known = 4.0 / 3.0 * PI * RADIUS.powi(3);
    // Chords of about 1.6 mm lie inside of the ball.
    assert!((volume / known - 1.0).abs() < 0.01, "{volume}");
}

/// Seen from above only: an open skin that ends where the points end.
#[test]
fn an_open_cloud_stays_open() {
    let top: Vec<DVec3> = ball().into_iter().filter(|p| p.z > 10.0).collect();
    let mesh = mesh(&top, None).unwrap();
    assert!(!mesh.is_closed());
    let lowest = mesh.vertices.iter().map(|p| p.z).fold(f64::MAX, f64::min);
    assert!((7.0..11.0).contains(&lowest), "{lowest}");
    let area = mesh.properties(1.0).area;
    let known = 2.0 * PI * RADIUS * 10.0;
    assert!((area / known - 1.0).abs() < 0.3, "{area}");
}

#[test]
fn thinning_keeps_true_points() {
    let points = ball();
    let kept = thinned(&points, 5.0);
    assert!((100..400).contains(&kept.len()), "{}", kept.len());
    assert!(kept.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(mesh(&points[..20], None), Err(CloudError::TooFew));
}
