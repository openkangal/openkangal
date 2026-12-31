// SPDX-License-Identifier: AGPL-3.0-or-later
//! The reference features a fitted shape becomes: they keep where they are
//! (`Explicit`, without a source), so sketches and other features rest on
//! them as on any plane, line or point.

use super::fit::{Fit, Shape};
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::gsd_primitive::GsdSphere;
use crate::reference::{LineDef, PlaneDef, PointDef};
use crate::wireframe::{CircleMode, WireCircle};
use glam::DVec3;
use kangal_kernel::geom::Plane;

/// The plane through `origin` square to `normal`, its first axis as near as
/// can be to the part's X (Y when the plane looks along X).
pub fn plane_across(origin: DVec3, normal: DVec3) -> Plane {
    let like = if normal.x.abs() < 0.9 {
        DVec3::X
    } else {
        DVec3::Y
    };
    let x = (like - like.dot(normal) * normal).normalize();
    Plane {
        origin,
        x,
        y: normal.cross(x),
    }
}

fn plane(p: Plane) -> FeatureKind {
    FeatureKind::RefPlane(PlaneDef::Explicit {
        origin: p.origin.to_array(),
        x: p.x.to_array(),
        y: p.y.to_array(),
        link: None,
    })
}

fn point(at: DVec3) -> FeatureKind {
    FeatureKind::RefPoint(PointDef::Explicit {
        at: at.to_array(),
        link: None,
    })
}

/// The two ends of the axis of a round shape over its region, from the lower to
/// the higher place in the part, with the radius at each.
pub fn axis_of(fit: &Fit) -> Option<[(DVec3, f64); 2]> {
    let Shape::Round {
        origin,
        axis,
        radius,
        half,
    } = fit.shape
    else {
        return None;
    };
    let mut ends = fit
        .along
        .map(|h| (origin + h * axis, (radius + h * half.tan()).max(0.0)));
    let way = ends[1].0 - ends[0].0;
    let most = way.abs().max_element();
    let sign: f64 = way.to_array().into_iter().filter(|v| v.abs() == most).sum();
    if sign < 0.0 {
        ends.swap(0, 1);
    }
    Some(ends)
}

/// The first datum of `fit`: its plane, its axis or its centre.
pub fn first(fit: &Fit) -> (&'static str, FeatureKind) {
    match (fit.shape, axis_of(fit)) {
        (Shape::Plane { normal, .. }, _) => ("Plane", plane(plane_across(fit.middle, normal))),
        (_, Some([(start, _), (end, _)])) => (
            "Line",
            FeatureKind::RefLine(LineDef::Explicit {
                start: start.to_array(),
                end: end.to_array(),
                link: None,
            }),
        ),
        _ => ("Point", point(fit.middle)),
    }
}

/// Adds what shows the size of a round shape: the circle of a cylinder in its
/// middle, those of a cone at its ends, each with its centre and their plane;
/// the sphere about its centre `first`.
pub fn add_round(doc: &mut Document, fit: &Fit, first: FeatureId) {
    if let Shape::Sphere { radius, .. } = fit.shape {
        let sphere = GsdSphere {
            center: Some(Reference::Plane(first)),
            radius,
            whole: true,
            ..GsdSphere::default()
        };
        doc.add("Sphere", FeatureKind::Sphere(sphere));
        return;
    }
    let (Some([a, b]), Shape::Round { half, .. }) = (axis_of(fit), fit.shape) else {
        return;
    };
    let Some(way) = (b.0 - a.0).try_normalize() else {
        return;
    };
    let support = doc.add("Plane", plane(plane_across(fit.middle, way)));
    let circles = if half == 0.0 {
        vec![(fit.middle, a.1)]
    } else {
        vec![a, b]
    };
    for (at, radius) in circles.into_iter().filter(|c| c.1 > 1e-3) {
        let center = doc.add("Point", point(at));
        let circle = WireCircle {
            center: Some(Reference::Plane(center)),
            support: Some(Reference::Plane(support)),
            radius,
            ..WireCircle::new(CircleMode::CenterRadius)
        };
        doc.add("Circle", FeatureKind::Circle(circle));
    }
}
