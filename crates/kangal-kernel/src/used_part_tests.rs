// SPDX-License-Identifier: AGPL-3.0-or-later
//! The used part of a face cut out of a ball and of a plane.

use super::*;
use crate::brep::{CoEdge, Curve};
use crate::bspline::BsplineCurve;
use crate::geom::{Frame, Plane};
use crate::surface::Sphere;
use std::sync::Arc;

/// A face of `surface` with straight lines in `(x, y)` between `corners`, laid
/// onto it by `on`.
fn cut(surface: Surface, corners: &[DVec2], on: impl Fn(DVec2) -> DVec3) -> Solid {
    let n = corners.len();
    let mut s = Solid::default();
    let v: Vec<usize> = corners.iter().map(|c| s.add_vertex(on(*c))).collect();
    let edges: Vec<usize> = (0..n)
        .map(|k| {
            let (a, b) = (corners[k], corners[(k + 1) % n]);
            let c = BsplineCurve::approximate(|t| on(a.lerp(b, t)), 0.0, 1.0, false, 3, 1e-8);
            let c = Curve::Bspline(Arc::new(c.unwrap().curve));
            s.add_edge(c, [0.0, 1.0], v[k], v[(k + 1) % n], false)
        })
        .collect();
    let lp = edges.into_iter().map(CoEdge::fwd).collect();
    let f = s.add_face(surface, false, vec![lp]);
    s.add_lump(vec![f]);
    s.into_sheet()
}

const FOUR: [DVec2; 4] = [
    DVec2::new(-20.0, -10.0),
    DVec2::new(20.0, 0.0),
    DVec2::new(20.0, 25.0),
    DVec2::new(-15.0, 20.0),
];

#[test]
fn a_part_of_a_ball_with_four_sides() {
    let ball = Surface::Sphere(Sphere {
        frame: Frame::WORLD,
        radius: 50.0,
    });
    let on = |q: DVec2| q.extend((2500.0 - q.length_squared()).sqrt());
    let solid = cut(ball, &FOUR, on);
    let part = used_part(&solid, 0, 1e-3).unwrap();
    assert!(part.deviation <= 1e-3, "{}", part.deviation);
    for k in 0..100 {
        let uv = DVec2::new((k / 10) as f64, (k % 10) as f64) / 9.0;
        let r = part.surface.eval(uv).length();
        assert!((r - 50.0).abs() < 2e-3, "{r}");
    }
    // Every side lies on its own edge.
    let ends = [
        DVec2::new(0.5, 0.0),
        DVec2::new(1.0, 0.5),
        DVec2::new(0.5, 1.0),
        DVec2::new(0.0, 0.5),
    ];
    for (side, uv) in part.sides.iter().zip(ends) {
        let p = part.surface.eval(uv);
        let e = &solid.edges[side[0]];
        let off = (0..=400)
            .map(|k| e.eval(f64::from(k) / 400.0).distance(p))
            .fold(f64::MAX, f64::min);
        assert!(off < 0.1, "{off}");
    }
}

#[test]
fn outlines_without_four_sides_are_refused() {
    let plane = || {
        Surface::Plane(Plane {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
        })
    };
    let on = |q: DVec2| q.extend(0.0);
    let three = cut(plane(), &FOUR[..3], on);
    let refused = used_part(&three, 0, 1e-3).err();
    assert_eq!(refused, Some(UsedPartError::Corners { found: 3 }));
    // An arrow head: one corner goes in, and the map folds over it.
    let arrow = [
        DVec2::new(0.0, 0.0),
        DVec2::new(30.0, 0.0),
        DVec2::new(8.0, 8.0),
        DVec2::new(0.0, 30.0),
    ];
    let folds = used_part(&cut(plane(), &arrow, on), 0, 1e-3).err();
    assert_eq!(folds, Some(UsedPartError::Folds));
}
