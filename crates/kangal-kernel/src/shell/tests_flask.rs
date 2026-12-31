// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shell of a flask: a turned body with a large rounded shoulder and a
//! rounded neck, opened at the top (docs/design/shell.md).

use super::tests::*;
use super::*;
use crate::curve::Curve;
use crate::fillet::fillet;
use crate::geom::Plane;
use crate::measure::solid_properties;
use crate::profile::{find_loops, regions, Curve2};
use crate::revolve::revolve;
use crate::surface::Surface;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// The circular edge of radius `r` at height `z` about the z axis.
fn ring(s: &Solid, r: f64, z: f64) -> usize {
    (0..s.edges.len())
        .find(|&e| match &s.edges[e].curve {
            Curve::Circle(c) => (c.radius - r).abs() < 1e-9 && (c.center.z - z).abs() < 1e-9,
            _ => false,
        })
        .expect("the ring")
}

/// The flask's outside, its shoulder rounded by `shoulder` and its neck by
/// `neck`.
fn flask(shoulder: f64, neck: f64) -> Solid {
    let p = [
        [0.0, 0.0],
        [34.0, 0.0],
        [36.0, 2.0],
        [36.0, 160.0],
        [14.0, 185.0],
        [14.0, 205.0],
        [0.0, 205.0],
    ]
    .map(DVec2::from);
    let lines: Vec<Curve2> = (0..p.len())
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
    let (s, _) = revolve(
        &plane,
        &regions(&find_loops(&lines, 1e-9)),
        DVec2::ZERO,
        DVec2::Y,
        TAU,
    )
    .unwrap();
    let e = ring(&s, 36.0, 160.0);
    let s = fillet(&s, &[e], shoulder).unwrap().solid;
    let e = ring(&s, 14.0, 185.0);
    fillet(&s, &[e], neck).unwrap().solid
}

/// The volume within the flask's outside moved in by `t`, up to its top, by
/// strips along the axis: straight lines and the two arcs.
fn turned(t: f64, shoulder: f64, neck: f64) -> f64 {
    // The slope of the shoulder cone: from (36, 160) to (14, 185).
    let (dx, dz) = (-22.0f64, 25.0f64);
    let len = dx.hypot(dz);
    let n = DVec2::new(dz, -dx) / len;
    // Arc centres: `shoulder` inside the wall and the cone, `neck` outside
    // the cone and the neck.
    let on = |x: f64, d: f64| 160.0 + ((36.0 * n.x + d) - x * n.x) / n.y;
    let c1 = DVec2::new(36.0 - shoulder, on(36.0 - shoulder, -shoulder));
    let c2 = DVec2::new(14.0 + neck, on(14.0 + neck, neck));
    let (r1, r2) = (shoulder - t, neck + t);
    let (z1, z2) = (c1.y + n.y * r1, c2.y - n.y * r2);
    let foot = 34.0 - t * 2f64.sqrt();
    let radius = |z: f64| {
        if z < c1.y {
            (foot + z).min(36.0 - t)
        } else if z < z1 {
            c1.x + (r1 * r1 - (z - c1.y).powi(2)).max(0.0).sqrt()
        } else if z < z2 {
            (36.0 * n.x - t - (z - 160.0) * n.y) / n.x
        } else if z < c2.y {
            c2.x - (r2 * r2 - (z - c2.y).powi(2)).max(0.0).sqrt()
        } else {
            14.0 - t
        }
    };
    let m = 2_000_000;
    let h = (205.0 - t) / m as f64;
    (0..m)
        .map(|k| radius(t + h * (k as f64 + 0.5)).powi(2) * h)
        .sum::<f64>()
        * TAU
        / 2.0
}

/// The shoulder's ball reaches the axis (18 on a radius of 36: a horn
/// torus, a swept face known in closed form) or passes it (20); a ring
/// torus (12) beside them.
#[test]
fn a_flask_is_shelled_in_closed_form() {
    for shoulder in [18.0, 20.0, 12.0] {
        let s = flask(shoulder, 8.0);
        close(
            solid_properties(&s).unwrap().volume,
            turned(0.0, shoulder, 8.0),
            1e-7,
        );
        let top = plane_face(&s, [0.0, 0.0, 205.0], [0.0, 0.0, 1.0]);
        let spec = ShellSpec::new(0.8, 0.0).with_removed(vec![top]);
        let r = shell(&s, &spec).unwrap();
        close(
            solid_properties(&r.solid).unwrap().volume,
            turned(0.0, shoulder, 8.0) - turned(0.8, shoulder, 8.0),
            1e-6,
        );
        assert_eq!(crate::check::check_solid_deep(&r.solid), Ok(()));
        assert_eq!(r.solid.faces.len(), 15);
        // What keeps it fast (13 s with the volume in a release build
        // before, 0.2 s after): every round is known in closed form, and no
        // edge is a spline of hundreds of spans.
        for f in &r.solid.faces {
            if let Surface::Sweep(x) = &f.surface {
                assert!(x.revolved().is_some());
            }
            assert!(!matches!(f.surface, Surface::Bspline(_)));
        }
        let spline = |e: &crate::brep::Edge| !matches!(e.curve, Curve::Line(_) | Curve::Circle(_));
        assert!(!r.solid.edges.iter().any(spline));
    }
}
