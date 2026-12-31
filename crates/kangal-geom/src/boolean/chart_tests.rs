// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where points lie relative to a face, beside its corners.

use super::*;
use crate::brep::Solid;
use crate::bspline::BsplineCurve;
use crate::curve::Line;
use crate::geom::Plane;

/// A face whose left side is a gently bent B-spline that ends a little beside
/// its vertices, as fitted edges do. Past its upper end the face is over,
/// on whichever side of the curve's tangent a point lies.
#[test]
fn past_the_end_of_a_fitted_edge_is_outside() {
    const TALL: f64 = 24.0;
    // Bent towards the face, so that it leaves its end away from it.
    let bent = |y: f64| 0.2 * (1.0 - (2.0 * y / TALL - 1.0).powi(2));
    let points: Vec<DVec3> = (0..=8)
        .map(|k| {
            let y = TALL * k as f64 / 8.0;
            DVec3::new(bent(y), y, 0.0)
        })
        .collect();
    let at: Vec<f64> = (0..=8).map(|k| k as f64).collect();
    let side = BsplineCurve::interpolate_at(&points, &at, 3, false).unwrap();
    let off = DVec3::Y * 3e-7;
    let corners = [
        DVec3::ZERO + off,
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(10.0, TALL, 0.0),
        DVec3::new(0.0, TALL, 0.0) - off,
    ];
    let mut s = Solid::default();
    let v = corners.map(|p| s.add_vertex(p));
    let mut lp = Vec::new();
    for k in 0..3 {
        let (a, b) = (corners[k], corners[k + 1]);
        let line = Line {
            origin: a,
            dir: (b - a).normalize(),
        };
        let edge = s.add_edge(
            Curve::Line(line),
            [0.0, a.distance(b)],
            v[k],
            v[k + 1],
            false,
        );
        lp.push(CoEdge {
            edge,
            reversed: false,
        });
    }
    let edge = s.add_edge(
        Curve::Bspline(Arc::new(side)),
        [0.0, 8.0],
        v[0],
        v[3],
        false,
    );
    lp.push(CoEdge {
        edge,
        reversed: true,
    });
    s.add_face(Surface::Plane(Plane::XY), false, vec![lp]);
    let chart = FaceChart::new(&s.vertices, &s.edges, &s.faces[0]).unwrap();
    for past in [1e-5, 1e-3, 0.1, 0.3] {
        for aside in [-0.5, -0.02, -0.005, 0.005, 0.5] {
            let above = DVec3::new(aside * past, TALL + past, 0.0);
            assert_eq!(chart.contains(above), Where::Out, "{above}");
            let below = DVec3::new(aside * past, -past, 0.0);
            assert_eq!(chart.contains(below), Where::Out, "{below}");
        }
    }
    assert_eq!(chart.contains(DVec3::new(0.3, 12.0, 0.0)), Where::In);
    assert_eq!(chart.contains(DVec3::new(0.1, 12.0, 0.0)), Where::Out);
}
