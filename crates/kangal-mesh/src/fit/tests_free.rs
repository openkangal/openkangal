// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free regions and ways over a mesh.

use super::*;
use glam::DVec3;
use std::f64::consts::{FRAC_PI_2, TAU};

const RADIUS: f64 = 20.0;

/// A ball of radius 20 without its poles.
fn ball() -> Skin {
    let (around, up) = (120u32, 60u32);
    let point = |i: u32, k: u32| {
        let a = f64::from(k) / f64::from(around) * TAU;
        let b = (f64::from(i) / f64::from(up) - 0.5) * 2.8;
        RADIUS * DVec3::new(b.cos() * a.cos(), b.cos() * a.sin(), b.sin())
    };
    let points = (0..=up).flat_map(|i| (0..around).map(move |k| (i, k)));
    let points = points.map(|(i, k)| point(i, k)).collect();
    let mut triangles = Vec::new();
    for i in 0..up {
        for k in 0..around {
            let l = (k + 1) % around;
            let (a, b) = (i * around, (i + 1) * around);
            triangles.push([a + k, a + l, b + l]);
            triangles.push([a + k, b + l, b + k]);
        }
    }
    Skin::new(points, &triangles).unwrap()
}

fn near(skin: &Skin, p: DVec3) -> u32 {
    let away = |t: &u32| skin.middles[*t as usize].distance(p);
    let all = 0..skin.triangles() as u32;
    all.min_by(|a, b| away(a).total_cmp(&away(b))).unwrap()
}

/// 1.5 radians on a ball of radius 20 are 30 mm along a great circle, not along
/// the parallel both places lie on.
#[test]
fn the_way_over_a_ball_is_a_great_circle() {
    let skin = ball();
    let (b, half) = (0.8_f64, 1.0_f64);
    let at = |a: f64| RADIUS * DVec3::new(b.cos() * a.cos(), b.cos() * a.sin(), b.sin());
    let ends = [at(-half), at(half)];
    let foot = |p: DVec3| p.try_normalize().map(|n| RADIUS * n);
    let found = way(&skin, ends.map(|p| near(&skin, p)), ends, &foot).unwrap();
    let long: f64 = found.windows(2).map(|w| w[0].distance(w[1])).sum();
    let known = RADIUS * (ends[0].dot(ends[1]) / RADIUS / RADIUS).acos();
    assert!((long - known).abs() < 0.002 * known, "{long} {known}");
    let normal = ends[0].cross(ends[1]).normalize();
    let off = found.iter().map(|p| p.dot(normal).abs());
    assert!(off.fold(0.0, f64::max) < 0.1);
    assert_eq!([found[0], found[found.len() - 1]], ends);
}

#[test]
fn no_way_leads_over_a_gap() {
    let points = |x: f64| {
        [
            DVec3::X * x,
            DVec3::X * x + DVec3::X,
            DVec3::X * x + DVec3::Y,
        ]
    };
    let all: Vec<DVec3> = points(0.0).into_iter().chain(points(50.0)).collect();
    let skin = Skin::new(all, &[[0, 1, 2], [3, 4, 5]]).unwrap();
    let ends = [DVec3::ZERO, DVec3::X * 50.0];
    assert_eq!(way(&skin, [0, 1], ends, &|p| Some(p)), None);
}

/// It ends at the turn asked for, at the distance asked for, and at an edge.
#[test]
fn a_free_region_ends_where_it_is_told_to() {
    let skin = ball();
    let seed = [near(&skin, RADIUS * DVec3::X)];
    let reach = Reach {
        edge: 0.3,
        turn: 0.5,
        distance: 0.0,
    };
    let area = |r: Reach| -> f64 {
        let own = smooth_region(&skin, &seed, r);
        own.iter().map(|t| skin.areas[*t as usize]).sum()
    };
    let cap = |a: f64| TAU * RADIUS * RADIUS * (1.0 - a.cos());
    let turned = area(reach);
    assert!((turned / cap(0.5) - 1.0).abs() < 0.1, "{turned}");
    let near = area(Reach {
        turn: FRAC_PI_2,
        distance: 5.0,
        ..reach
    });
    assert!((near / (25.0 * TAU / 2.0) - 1.0).abs() < 0.2, "{near}");
    // The facets turn by 3 degrees: below that nothing joins.
    let alone = smooth_region(
        &skin,
        &seed,
        Reach {
            edge: 1e-3,
            ..reach
        },
    );
    assert!(alone.len() <= 2);
    let (points, normals) = region_points(&skin, &smooth_region(&skin, &seed, reach));
    for (p, n) in points.iter().zip(&normals) {
        assert!(n.dot(p.normalize()) > 0.99);
    }
}
