// SPDX-License-Identifier: AGPL-3.0-or-later
//! The B-rep distance leaf.

use super::Rng;
use crate::{BrepDistance, DistanceKind, DistanceLeaf, Graph, IntervalEval, PointEval, Tape};
use glam::DVec3;
use kangal_geom::boolean::subtract;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::{make_box, make_cylinder};
use std::sync::Arc;

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        ..Frame::WORLD
    }
}

/// An open-top housing 50 × 40 × 25 with 5 mm walls and floor, and a hole
/// of radius 6 through the floor.
pub(crate) fn housing() -> Solid {
    let block = make_box(&at(0.0, 0.0, 0.0), 50.0, 40.0, 25.0).unwrap();
    let pocket = make_box(&at(5.0, 5.0, 5.0), 40.0, 30.0, 25.0).unwrap();
    let cup = subtract(&block, &pocket).unwrap();
    let hole = make_cylinder(&at(25.0, 20.0, -1.0), 6.0, 10.0).unwrap();
    subtract(cup.solid().unwrap(), &hole)
        .unwrap()
        .solid()
        .unwrap()
        .clone()
}

/// Exact distance to the box `[lo, hi]`.
fn box_sdf(lo: DVec3, hi: DVec3, p: DVec3) -> f64 {
    let c = (lo + hi) * 0.5;
    let h = (hi - lo) * 0.5;
    let q = (p - c).abs() - h;
    q.max(DVec3::ZERO).length() + q.max_element().min(0.0)
}

#[test]
fn the_leaf_is_the_signed_distance_to_the_solid() {
    let leaf = BrepDistance::new("housing", &housing()).unwrap();
    assert_eq!(leaf.kind(), DistanceKind::Exact);
    assert_eq!(leaf.name(), "housing");
    // Points in the walls, in the pocket and outside, far from the hole:
    // the cup is the outer box minus the pocket box, exactly.
    let mut r = Rng::new(41);
    let mut n = 0;
    while n < 300 {
        let p = r.point(DVec3::new(-5.0, -5.0, -5.0), DVec3::new(55.0, 45.0, 30.0));
        if DVec3::new(p.x - 25.0, p.y - 20.0, 0.0).length() < 14.0 {
            continue;
        }
        n += 1;
        let outer = box_sdf(DVec3::ZERO, DVec3::new(50.0, 40.0, 25.0), p);
        // The pocket box runs far above the top so its nearest face is a
        // wall or the floor.
        let pocket = box_sdf(DVec3::new(5.0, 5.0, 5.0), DVec3::new(45.0, 35.0, 100.0), p);
        // max(outer, -pocket) is exact below the top; above it, it is a
        // bound: compare signs everywhere, values below the top.
        let want = outer.max(-pocket);
        let got = leaf.eval(p);
        assert_eq!(got < 0.0, want < 0.0, "side at {p}");
        assert!(got.abs() >= want.abs() - 1e-7, "{p}: {got} vs {want}");
        if p.z < 24.9 {
            assert!((got - want).abs() < 1e-7, "{p}: {got} vs {want}");
        }
        // The gradient is a unit vector.
        let g = leaf.gradient(p);
        assert!((g.length() - 1.0).abs() < 1e-9);
    }
    // In the hole: outside, by the distance to the hole's wall.
    let p = DVec3::new(27.0, 20.0, 2.5);
    assert!((leaf.eval(p) - 4.0).abs() < 1e-7);
    // Above the hole the floor's plane is not the nearest: the hole's rim
    // is (3 across, 10 down).
    let p = DVec3::new(28.0, 20.0, 15.0);
    assert!((leaf.eval(p) - 109.0f64.sqrt()).abs() < 1e-7);
}

#[test]
fn the_leaf_in_an_expression_keeps_intervals_and_pruning_sound() {
    let leaf: Arc<dyn DistanceLeaf> = Arc::new(BrepDistance::new("housing", &housing()).unwrap());
    let mut g = Graph::new();
    let h = g.leaf(leaf);
    let inner = g.offset(h, -1.5).unwrap();
    let gy = g.gyroid(5.0, 0.8).unwrap();
    let voids = g.difference(inner, gy).unwrap();
    let part = g.difference(h, voids).unwrap();
    let t = Tape::new(&g, part).unwrap();
    let mut ie = IntervalEval::new();
    let mut pe = PointEval::new();
    let mut r = Rng::new(42);
    for _ in 0..200 {
        let lo = r.point(DVec3::splat(-3.0), DVec3::new(52.0, 42.0, 27.0));
        let hi = lo + DVec3::splat(r.range(0.2, 4.0));
        let iv = ie.eval(&t, lo, hi);
        let short = ie.simplify(&t);
        for _ in 0..5 {
            let p = r.point(lo, hi);
            let v = pe.eval(&t, p);
            assert!(iv.contains(v), "{v} not in {iv:?}");
            if let Some(s) = &short {
                assert_eq!(pe.eval(s, p).to_bits(), v.to_bits());
            }
        }
    }
}
