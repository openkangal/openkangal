// SPDX-License-Identifier: AGPL-3.0-or-later
//! The regions of small elements along seams.

use super::*;
use kangal_analysis::Region as Around;

fn fillet(path: Vec<DVec3>) -> WeldShape {
    WeldShape::Fillet { path, throat: 4.0 }
}

fn heights(all: &[Influence]) -> Vec<f64> {
    let of = |i: &Influence| match i.region {
        Around::Cylinder { height, radius, .. } => {
            assert!((radius - 8.0).abs() < 1e-9, "{radius}");
            height
        }
        _ => panic!("a cylinder"),
    };
    all.iter().map(of).collect()
}

#[test]
fn a_straight_seam_has_one_region_and_a_corner_two() {
    let points = [[0.0, 0.0], [20.0, 0.0], [60.0, 0.0], [60.0, 30.0]];
    let points = points.map(|[x, y]| DVec3::new(x, y, 0.0));
    let one = along(&[&fillet(points[..3].to_vec())]);
    assert_eq!(one[0].size, 4.0);
    assert_eq!(heights(&one), [60.0]);
    let two = along(&[&fillet(points.to_vec())]);
    assert_eq!(heights(&two), [60.0, 30.0]);
}

/// A closed ring is followed all round by pieces that stay within half a
/// throat of it.
#[test]
fn a_ring_is_followed() {
    let radius = 50.0;
    let at = |i: usize| {
        let angle = i as f64 / 90.0 * std::f64::consts::TAU;
        radius * DVec3::new(angle.cos(), angle.sin(), 0.0)
    };
    let ring: Vec<DVec3> = (0..=90).map(at).collect();
    let pieces = straight(&ring, 2.0);
    assert!((6..20).contains(&pieces.len()), "{}", pieces.len());
    for [a, b] in &pieces {
        assert!(radius - (0.5 * (*a + *b)).length() <= 2.0 + 1e-9);
    }
    assert!(pieces[0][0].distance(pieces[pieces.len() - 1][1]) < 1e-9);
}

/// A butt weld has two elements over its plates; a seam of many metres gets
/// larger ones, and a wider region with them.
#[test]
fn the_size_goes_by_the_throat_and_the_length() {
    let path = vec![DVec3::ZERO, DVec3::new(100.0, 0.0, 0.0)];
    let out = vec![DVec3::Z; 2];
    let butt = WeldShape::Butt {
        path,
        throat: 6.0,
        out,
    };
    assert_eq!(along(&[&butt])[0].size, 3.0);
    let long = fillet(vec![DVec3::ZERO, DVec3::new(20_000.0, 0.0, 0.0)]);
    assert_eq!(along(&[&long])[0].size, 20.0);
}
