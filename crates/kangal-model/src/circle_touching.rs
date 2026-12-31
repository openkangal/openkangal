// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Circle types that touch elements (docs/design/wireframe.md, Circle):
//! two elements and a radius, three elements, a centre and an element, built
//! on [`kangal_kernel::gsd_wire::touching`].

use crate::body::Failure;
use crate::build::Build;
use crate::doc::{Document, Reference};
use crate::wireframe::{self as wf, BodyOf, CircleMode, WireCircle};
use glam::DVec3;
use kangal_kernel::curve::{Circle, Curve};
use kangal_kernel::gsd_wire::touching::{
    touching_from, touching_three, touching_two, Touched, Touching,
};
use kangal_kernel::gsd_wire::GsdWireError;
use kangal_kernel::wireframe::Piece;
use std::f64::consts::{PI, TAU};

/// The curve or the point `r` stands for.
fn touched(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<Touched, Failure> {
    let geo = wf::gather_all(doc, built, body_of, [r])?;
    if geo.has_surfaces() {
        return Err("err_circle_element".into());
    }
    match (geo.points.as_slice(), geo.curves.is_empty()) {
        ([p], true) => Ok(Touched::Point(*p)),
        (_, false) => Ok(Touched::Curve(geo.curves)),
        _ => Err("err_circle_element".into()),
    }
}

fn failed(e: GsdWireError) -> Failure {
    match e {
        GsdWireError::NotPlanar => "err_circle_plane",
        GsdWireError::NoResult => "err_circle_no_touch",
        _ => "err_circle_elements",
    }
    .into()
}

/// Every circle the definition allows, in the order of its solutions.
fn solutions(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    def: &WireCircle,
) -> Result<Vec<Touching>, Failure> {
    let elements = def
        .elements
        .iter()
        .map(|r| touched(doc, built, body_of, r))
        .collect::<Result<Vec<_>, _>>()?;
    let support = match &def.support {
        Some(r) => Some(wf::plane(doc, built, body_of, r)?),
        None => None,
    };
    match (def.mode, elements.as_slice()) {
        (CircleMode::TwoElements, [a, b]) => {
            if def.radius <= kangal_kernel::tol::LINEAR {
                return Err("err_gsd_circle_radius".into());
            }
            touching_two([a, b], support, def.radius).map_err(failed)
        }
        (CircleMode::ThreeElements, [Touched::Point(a), Touched::Point(b), Touched::Point(c)]) => {
            let circle = kangal_kernel::wireframe::circle_through(*a, *b, *c)
                .ok_or("err_gsd_circle_line")?;
            Ok(vec![Touching {
                circle,
                at: vec![*a, *b, *c],
            }])
        }
        (CircleMode::ThreeElements, [a, b, c]) => {
            touching_three([a, b, c], support).map_err(failed)
        }
        (CircleMode::CenterElement, [element]) => {
            let center = def.center.as_ref().ok_or("err_gsd_circle_center")?;
            let center = wf::point(doc, built, body_of, center)?;
            touching_from(center, element, support).map_err(failed)
        }
        _ => Err("err_gsd_missing".into()),
    }
}

/// The circle, or its part between the touching points: from the first
/// element to the last (through the second of three), or the rest of it.
pub(crate) fn piece(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    def: &WireCircle,
) -> Result<Piece, Failure> {
    let mut found = solutions(doc, built, body_of, def)?;
    let one = found.swap_remove(def.solution as usize % found.len());
    if def.whole {
        return Ok((Curve::Circle(one.circle), [0.0, TAU]));
    }
    match one.at.as_slice() {
        [a, b, c] => part(
            [*a, *c],
            wf::arc_through(&one.circle, *b, *c),
            def.other_part,
        ),
        [a, b] => part([*a, *b], shorter(&one.circle, *b), def.other_part),
        // About a centre: the angles count from the touching point.
        _ => {
            let mut end = def.end;
            while end <= def.start {
                end += TAU;
            }
            if end - def.start >= TAU - 1e-12 {
                return Err("err_gsd_circle_angles".into());
            }
            Ok((Curve::Circle(one.circle), [def.start, end]))
        }
    }
}

/// The arc from the circle's first axis to `to`, the short way.
fn shorter(circle: &Circle, to: DVec3) -> Piece {
    let end = wf::angle_on(circle, to);
    if end <= PI {
        return (Curve::Circle(*circle), [0.0, end]);
    }
    let y = -circle.y;
    (Curve::Circle(Circle { y, ..*circle }), [0.0, TAU - end])
}

/// `arc`, or the rest of its circle, between the two `ends`.
fn part(ends: [DVec3; 2], arc: Piece, other: bool) -> Result<Piece, Failure> {
    if ends[0].distance(ends[1]) <= kangal_kernel::tol::LINEAR {
        return Err("err_gsd_circle_angles".into());
    }
    let (curve, [_, end]) = arc;
    Ok(if other {
        (curve, [end, TAU])
    } else {
        (curve, [0.0, end])
    })
}
