// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bound of a part of a surface against the surface itself.

use super::*;
use crate::geom::Frame;
use crate::surface::{Surface, Torus};
use std::f64::consts::TAU;

/// A sheet 100 long and 40 wide, flat but for a fold of radius about 1 across
/// its middle.
fn folded() -> BsplineSurface {
    let line: Vec<DVec3> = (0..=40)
        .map(|i| {
            let x = f64::from(i) * 2.5 - 50.0;
            DVec3::new(x, 0.0, (x * x + 1.0).sqrt() * 0.6)
        })
        .collect();
    let knots: Vec<f64> = [0.0; 3]
        .into_iter()
        .chain((0..=38).map(|i| f64::from(i) / 38.0))
        .chain([1.0; 3])
        .collect();
    let points = line
        .iter()
        .flat_map(|&p| [p, p + DVec3::Y * 40.0])
        .collect();
    BsplineSurface::new(
        [3, 1],
        [knots, vec![0.0, 0.0, 1.0, 1.0]],
        [41, 2],
        points,
        None,
    )
    .unwrap()
}

fn sharpest(s: &BsplineSurface, u: [f64; 2], v: [f64; 2]) -> f64 {
    let mut k = 0.0f64;
    for i in 0..=60 {
        for j in 0..=6 {
            let at = |r: [f64; 2], x: f64| r[0] + (r[1] - r[0]) * x;
            let uv = DVec2::new(at(u, f64::from(i) / 60.0), at(v, f64::from(j) / 6.0));
            if let Some((a, b)) = s.curvatures(uv) {
                k = k.max(a.abs()).max(b.abs());
            }
        }
    }
    1.0 / k
}

#[test]
fn a_part_has_its_own_bound() {
    let s = folded();
    let all = s.min_radius();
    assert_eq!(s.min_radius_in([0.0, 1.0], [0.0, 1.0]), all);
    assert!(s.min_radius_in([0.0, 0.2], [0.0, 1.0]) > 100.0 * all);
    for k in 0..20 {
        let u = [f64::from(k) / 20.0, f64::from(k + 1) / 20.0];
        let bound = s.min_radius_in(u, [0.2, 0.4]);
        assert!(bound >= all && bound <= sharpest(&s, u, [0.2, 0.4]));
    }
}

#[test]
fn the_part_near_a_point_grows_with_the_reach() {
    let s = folded();
    let uv = DVec2::new(0.1, 0.5);
    assert!(s.min_radius_near(uv, 5.0) > 100.0 * s.min_radius());
    assert_eq!(s.min_radius_near(uv, 60.0), s.min_radius());
    assert_eq!(s.min_radius_near(uv, f64::INFINITY), s.min_radius());
}

#[test]
fn a_part_over_the_seam_of_a_closed_surface() {
    let torus = Surface::Torus(Torus {
        frame: Frame::WORLD,
        major: 10.0,
        minor: 2.0,
    });
    let s = BsplineSurface::from_surface(&torus, [0.0, TAU], [0.0, TAU])
        .unwrap()
        .surface;
    for du in [-3.0, -0.05, 0.0, 0.4, 2.9] {
        let bound = s.min_radius_in([du, du + 0.1], [du - 0.1, du]);
        assert!((s.min_radius()..=2.0).contains(&bound), "{bound}");
        let near = s.min_radius_near(DVec2::splat(du), 0.1);
        assert!((s.min_radius()..=2.0).contains(&near), "{near}");
    }
}

/// A range that runs backwards or is no number has the bound of the whole surface, flat or
/// closed round.
#[test]
fn a_range_without_sense_has_the_bound_of_all() {
    let s = folded();
    let all = s.min_radius();
    for u in [[0.2, 0.1], [f64::NAN, 0.1], [0.0, f64::NAN]] {
        assert_eq!(s.min_radius_in(u, [0.0, 1.0]), all, "{u:?}");
    }
    let round = Bending {
        at: [vec![0.0, 1.0, 2.0, 3.0], vec![0.0, 1.0]],
        samples: Vec::new(),
    };
    for range in [[2.5, 0.5], [f64::NAN, 1.0], [f64::NEG_INFINITY, 1.0]] {
        assert_eq!(round.round(0, range, true), [0, 3], "{range:?}");
    }
}
