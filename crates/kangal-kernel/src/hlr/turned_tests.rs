// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every circle of a turned part seen aslant is drawn as far as it is seen:
//! the drawn length of each against the one worked out by hand.

use super::*;
use crate::curve::Curve;
use crate::geom::Plane;
use crate::profile::{find_loops, regions, Curve2};
use crate::revolve::revolve;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

/// A pin Ø4 below z = 0, a shaft Ø10 to z = 30 with a chamfer of 1 at its
/// top; turned about z.
fn shaft() -> Solid {
    let p = [
        (0.0, -14.0),
        (2.0, -14.0),
        (2.0, 0.0),
        (5.0, 0.0),
        (5.0, 30.0),
        (4.0, 31.0),
        (0.0, 31.0),
    ]
    .map(|(r, z)| DVec2::new(r, z));
    let curves: Vec<Curve2> = (0..p.len())
        .map(|i| Curve2::Line {
            a: p[i],
            b: p[(i + 1) % p.len()],
        })
        .collect();
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let regs = regions(&find_loops(&curves, 1e-9));
    revolve(&plane, &regs, DVec2::ZERO, DVec2::Y, TAU)
        .unwrap()
        .0
}

/// The view of an eye at `azimuth` about z and `up` above the xy plane.
fn seen_from(azimuth: f64, up: f64) -> ViewFrame {
    let x = DVec3::new(-azimuth.sin(), azimuth.cos(), 0.0);
    let flat = DVec3::new(azimuth.cos(), azimuth.sin(), 0.0);
    let eye = flat * up.cos() + DVec3::Z * up.sin();
    ViewFrame {
        origin: DVec3::ZERO,
        x,
        y: eye.cross(x),
    }
}

/// The length on paper of a circle of radius `r` about z between the angles
/// `a` and `b` from the eye's azimuth, seen from `up`.
fn arc(r: f64, up: f64, a: f64, b: f64) -> f64 {
    let n = 2000;
    let h = (b - a) / n as f64;
    let speed = |k: usize| {
        let t = a + (k as f64 + 0.5) * h;
        r * (t.cos().powi(2) + (t.sin() * up.sin()).powi(2)).sqrt()
    };
    (0..n).map(speed).sum::<f64>() * h
}

fn drawn(p: &Prim) -> f64 {
    match p {
        Prim::Line { a, b } => a.distance(*b),
        Prim::Polyline { points, closed } => {
            let open: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
            let back = points[points.len() - 1].distance(points[0]);
            open + if *closed { back } else { 0.0 }
        }
        other => panic!("{other:?}"),
    }
}

/// The visible length of the circle of radius `r` at height `z`.
fn circle(s: &Solid, edges: &[ProjectedEdge], r: f64, z: f64) -> f64 {
    let on = |e: &&ProjectedEdge| {
        let Some((0, k)) = e.source.filter(|x| x.1 < s.edges.len()) else {
            return false;
        };
        let Curve::Circle(c) = &s.edges[k].curve else {
            return false;
        };
        e.visible && (c.radius - r).abs() < 1e-9 && (c.center.z - z).abs() < 1e-9
    };
    edges.iter().filter(on).map(|e| drawn(&e.prim)).sum()
}

#[test]
fn the_circles_of_a_turned_part_are_drawn_as_far_as_they_are_seen() {
    let s = shaft();
    let iso = (1.0 / 3f64.sqrt()).asin();
    let half = FRAC_PI_2;
    // The four isometric directions, some between, and the seam ahead.
    for azimuth in [45.0, 135.0, 225.0, 315.0, 0.0, 10.0, 77.0, 180.0, 291.0] {
        for up in [iso, -iso, 0.35, -1.0] {
            let frame = seen_from(f64::to_radians(azimuth), up);
            let edges = project(&[&s], &frame, &HlrOptions::default()).unwrap();
            // Seen from above the chamfer (45 degrees) faces the eye
            // further round than the shaft, from below less far; its top
            // circle is seen whole from above.
            let round = (-up.tan()).clamp(-1.0, 1.0).acos();
            let edge = round.max(half);
            // From below the pin hides what lies behind it of the shoulder.
            let behind = (2.0 / 5.0f64).asin();
            let want = if up > 0.0 {
                [
                    (2.0, -14.0, arc(2.0, up, -half, half)),
                    (2.0, 0.0, 0.0),
                    (5.0, 0.0, arc(5.0, up, -half, half)),
                    (5.0, 30.0, arc(5.0, up, -edge, edge)),
                    (4.0, 31.0, arc(4.0, up, 0.0, TAU)),
                ]
            } else {
                [
                    (2.0, -14.0, arc(2.0, up, 0.0, TAU)),
                    (2.0, 0.0, arc(2.0, up, -half, half)),
                    (5.0, 0.0, arc(5.0, up, behind - PI, PI - behind)),
                    (5.0, 30.0, arc(5.0, up, -half, half)),
                    (4.0, 31.0, arc(4.0, up, -round, round)),
                ]
            };
            for (r, z, want) in want {
                let got = circle(&s, &edges, r, z);
                assert!(
                    (got - want).abs() < 0.03,
                    "r {r} z {z} from {azimuth} up {up}: {got} drawn, {want} seen"
                );
            }
            // The outlines: the shaft's two over their whole length.
            let long = edges.iter().filter(|e| {
                e.visible
                    && e.kind == EdgeKind::Silhouette
                    && (drawn(&e.prim) - 30.0 * up.cos()).abs() < 1e-3
            });
            assert_eq!(long.count(), 2, "from {azimuth} up {up}");
        }
    }
    assert!((arc(3.0, FRAC_PI_2, 0.0, FRAC_PI_4) - 3.0 * FRAC_PI_4).abs() < 1e-9);
}
