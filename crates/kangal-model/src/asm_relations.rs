// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an assembly constraint asks of two elements, as relations of the 3D
//! solver (docs/design/assembly.md "Constraints"): the elements each kind
//! takes, the value they have now, and the round faces that touch along a
//! line (docs/design/product-drawing-options.md).

use crate::asm_constraint::{geometric, v3, AngleMode, ConstraintKind, Element};
use crate::asm_limits::Tangent;
use crate::asm_seats;
use glam::DVec3;
use kangal_solve::rigid::Relation;

/// The value the elements have now, for a new Offset (signed distance) or
/// Angle (radians).
pub fn measure(kind: &ConstraintKind, a: &Element, b: &Element) -> Option<f64> {
    let (a, b) = (&a.no_cone(), &b.no_cone());
    match kind {
        ConstraintKind::Offset { .. } => {
            let (point, origin, normal) = match (*a, *b) {
                // Two planes: the first one's normal is positive.
                (Element::Plane { origin, normal }, Element::Plane { origin: pb, .. }) => {
                    (pb, origin, normal)
                }
                (Element::Point(p), Element::Plane { origin, normal }) => (p, origin, normal),
                (Element::Plane { origin, normal }, Element::Point(p)) => (p, origin, normal),
                // A line parallel to the plane: any of its points.
                (Element::Line { origin: p, .. }, Element::Plane { origin, normal })
                | (Element::Plane { origin, normal }, Element::Line { origin: p, .. }) => {
                    (p, origin, normal)
                }
                _ => return None,
            };
            Some(normal.normalize().dot(point - origin))
        }
        ConstraintKind::Angle { .. } => {
            let (da, db) = (a.direction()?.normalize(), b.direction()?.normalize());
            Some(da.dot(db).clamp(-1.0, 1.0).acos())
        }
        _ => None,
    }
}

/// The relation of a Planar angle: the first element's direction is the
/// second's turned about the axis, a line or axis of the first or the
/// second element's component.
pub fn planar(
    kind: &ConstraintKind,
    (ba, a): (usize, Element),
    (bb, b): (usize, Element),
    (bc, axis): (usize, Element),
) -> Result<Vec<Relation>, &'static str> {
    let ConstraintKind::Angle { angle, sector, .. } = *kind else {
        return Ok(Vec::new());
    };
    let (Some(da), Some(db)) = (a.direction(), b.direction()) else {
        return Err("err_asm_angle_types");
    };
    let k = match axis {
        Element::Line { dir, .. } | Element::Cylinder { dir, .. } | Element::Cone { dir, .. } => {
            dir
        }
        _ => return Err("err_asm_planar_axis"),
    };
    let theta = geometric(angle, sector);
    Ok(vec![if bc == bb {
        Relation::Turned {
            a: (ba, v3(da)),
            b: (bb, v3(db)),
            axis: v3(k),
            angle: theta,
        }
    } else if bc == ba {
        Relation::Turned {
            a: (bb, v3(db)),
            b: (ba, v3(da)),
            axis: v3(k),
            angle: -theta,
        }
    } else {
        return Err("err_asm_planar_axis");
    }])
}

/// The relations a constraint makes between elements `a` of body `ba` and
/// `b` of body `bb` (in the bodies' own coordinates), or the i18n key of
/// why these elements do not suit it.
pub fn relations(
    kind: &ConstraintKind,
    tangent: Option<Tangent>,
    ba: usize,
    a: Element,
    bb: usize,
    b: Element,
) -> Result<Vec<Relation>, &'static str> {
    use Element as E;
    if *kind == ConstraintKind::Contact {
        if let Some(made) = asm_seats::seat((ba, a), (bb, b)) {
            return made;
        }
    }
    let (a, b) = (a.no_cone(), b.no_cone());
    let line = |o: DVec3, d: DVec3, body| (body, v3(o), v3(d));
    let axes = |oa: DVec3, da: DVec3, ob: DVec3, db: DVec3| {
        vec![
            Relation::Parallel {
                a: (ba, v3(da)),
                b: (bb, v3(db)),
                sign: None,
            },
            Relation::PointLine {
                a: (ba, v3(oa)),
                b: line(ob, db, bb),
            },
        ]
    };
    let planes = |pa: DVec3, na: DVec3, pb: DVec3, nb: DVec3, sign: Option<f64>, d: f64| {
        vec![
            Relation::Parallel {
                a: (ba, v3(na)),
                b: (bb, v3(nb)),
                sign,
            },
            Relation::PointPlane {
                a: (ba, v3(pa)),
                b: line(pb, nb, bb),
                d,
            },
        ]
    };
    // A point of a and a plane of b, or the other way round.
    let point_plane = |a: Element, b: Element, d: f64| match (a, b) {
        (E::Point(p), E::Plane { origin, normal }) => Some(Relation::PointPlane {
            a: (ba, v3(p)),
            b: line(origin, normal, bb),
            d,
        }),
        (E::Plane { origin, normal }, E::Point(p)) => Some(Relation::PointPlane {
            a: (bb, v3(p)),
            b: line(origin, normal, ba),
            d,
        }),
        _ => None,
    };
    // A round face on the outside of a plane, or sunk to its far side.
    let side = if tangent == Some(Tangent::Inside) {
        -1.0
    } else {
        1.0
    };
    match *kind {
        ConstraintKind::Coincidence { orientation } => match (a.simple(), b.simple()) {
            (E::Point(pa), E::Point(pb)) => Ok(vec![Relation::PointPoint {
                a: (ba, v3(pa)),
                b: (bb, v3(pb)),
            }]),
            (E::Point(p), E::Line { origin, dir }) => Ok(vec![Relation::PointLine {
                a: (ba, v3(p)),
                b: line(origin, dir, bb),
            }]),
            (E::Line { origin, dir }, E::Point(p)) => Ok(vec![Relation::PointLine {
                a: (bb, v3(p)),
                b: line(origin, dir, ba),
            }]),
            (x @ E::Point(_), y @ E::Plane { .. }) | (x @ E::Plane { .. }, y @ E::Point(_)) => {
                Ok(point_plane(x, y, 0.0).into_iter().collect())
            }
            (
                E::Line {
                    origin: oa,
                    dir: da,
                },
                E::Line {
                    origin: ob,
                    dir: db,
                },
            ) => Ok(axes(oa, da, ob, db)),
            (E::Line { origin, dir }, E::Plane { origin: pb, normal }) => Ok(vec![
                Relation::Cosine {
                    a: (ba, v3(dir)),
                    b: (bb, v3(normal)),
                    cos: 0.0,
                },
                Relation::PointPlane {
                    a: (ba, v3(origin)),
                    b: line(pb, normal, bb),
                    d: 0.0,
                },
            ]),
            (E::Plane { origin: pa, normal }, E::Line { origin, dir }) => Ok(vec![
                Relation::Cosine {
                    a: (bb, v3(dir)),
                    b: (ba, v3(normal)),
                    cos: 0.0,
                },
                Relation::PointPlane {
                    a: (bb, v3(origin)),
                    b: line(pa, normal, ba),
                    d: 0.0,
                },
            ]),
            (
                E::Plane {
                    origin: pa,
                    normal: na,
                },
                E::Plane {
                    origin: pb,
                    normal: nb,
                },
            ) => Ok(planes(pa, na, pb, nb, orientation.sign(), 0.0)),
            _ => Err("err_asm_coincidence_types"),
        },
        ConstraintKind::Contact => match (a, b) {
            (
                E::Plane {
                    origin: pa,
                    normal: na,
                },
                E::Plane {
                    origin: pb,
                    normal: nb,
                },
            ) => Ok(planes(pa, na, pb, nb, Some(-1.0), 0.0)),
            (
                E::Cylinder {
                    origin,
                    dir,
                    radius,
                },
                E::Plane { origin: pb, normal },
            ) => Ok(vec![
                Relation::Cosine {
                    a: (ba, v3(dir)),
                    b: (bb, v3(normal)),
                    cos: 0.0,
                },
                Relation::PointPlane {
                    a: (ba, v3(origin)),
                    b: line(pb, normal, bb),
                    d: side * radius,
                },
            ]),
            (
                E::Plane { origin: pa, normal },
                E::Cylinder {
                    origin,
                    dir,
                    radius,
                },
            ) => Ok(vec![
                Relation::Cosine {
                    a: (bb, v3(dir)),
                    b: (ba, v3(normal)),
                    cos: 0.0,
                },
                Relation::PointPlane {
                    a: (bb, v3(origin)),
                    b: line(pa, normal, ba),
                    d: side * radius,
                },
            ]),
            (E::Sphere { center, radius }, plane @ E::Plane { .. }) => {
                Ok(point_plane(E::Point(center), plane, side * radius)
                    .into_iter()
                    .collect())
            }
            (plane @ E::Plane { .. }, E::Sphere { center, radius }) => {
                Ok(point_plane(plane, E::Point(center), side * radius)
                    .into_iter()
                    .collect())
            }
            (
                E::Cylinder {
                    origin: oa,
                    dir: da,
                    radius: ra,
                },
                E::Cylinder {
                    origin: ob,
                    dir: db,
                    radius: rb,
                },
            ) => {
                if let Some(t) = tangent {
                    return Ok(vec![
                        Relation::Parallel {
                            a: (ba, v3(da)),
                            b: (bb, v3(db)),
                            sign: None,
                        },
                        Relation::LineDistance {
                            a: (ba, v3(oa)),
                            b: line(ob, db, bb),
                            d: t.apart(ra, rb),
                        },
                    ]);
                }
                if (ra - rb).abs() > 1e-6 {
                    return Err("err_asm_contact_radius");
                }
                Ok(axes(oa, da, ob, db))
            }
            // A ball on a round face: its centre at a distance from the axis.
            (
                E::Sphere { center, radius: ra },
                E::Cylinder {
                    origin,
                    dir,
                    radius: rb,
                },
            ) => Ok(vec![Relation::LineDistance {
                a: (ba, v3(center)),
                b: line(origin, dir, bb),
                d: tangent.unwrap_or_default().apart(ra, rb),
            }]),
            (
                E::Cylinder {
                    origin,
                    dir,
                    radius: rb,
                },
                E::Sphere { center, radius: ra },
            ) => Ok(vec![Relation::LineDistance {
                a: (bb, v3(center)),
                b: line(origin, dir, ba),
                d: tangent.unwrap_or_default().apart(ra, rb),
            }]),
            _ => Err("err_asm_contact_types"),
        },
        ConstraintKind::Offset {
            distance,
            orientation,
        } => match (a, b) {
            (
                E::Plane {
                    origin: pa,
                    normal: na,
                },
                E::Plane {
                    origin: pb,
                    normal: nb,
                },
            ) => Ok(vec![
                Relation::Parallel {
                    a: (ba, v3(na)),
                    b: (bb, v3(nb)),
                    sign: orientation.sign(),
                },
                // Along the normal of the first plane, which gives its sign.
                Relation::PointPlane {
                    a: (bb, v3(pb)),
                    b: line(pa, na, ba),
                    d: distance,
                },
            ]),
            (x @ E::Point(_), y @ E::Plane { .. }) | (x @ E::Plane { .. }, y @ E::Point(_)) => {
                Ok(point_plane(x, y, distance).into_iter().collect())
            }
            // A line parallel to a plane at the distance (Offset is offered
            // between a line and a plane): a straight edge of a face is often
            // what a click near its border takes (the edge of a groove's
            // floor).
            (E::Line { origin, dir }, E::Plane { origin: pb, normal }) => Ok(vec![
                Relation::Cosine {
                    a: (ba, v3(dir)),
                    b: (bb, v3(normal)),
                    cos: 0.0,
                },
                Relation::PointPlane {
                    a: (ba, v3(origin)),
                    b: line(pb, normal, bb),
                    d: distance,
                },
            ]),
            (E::Plane { origin: pa, normal }, E::Line { origin, dir }) => Ok(vec![
                Relation::Cosine {
                    a: (bb, v3(dir)),
                    b: (ba, v3(normal)),
                    cos: 0.0,
                },
                Relation::PointPlane {
                    a: (bb, v3(origin)),
                    b: line(pa, normal, ba),
                    d: distance,
                },
            ]),
            _ => Err("err_asm_offset_types"),
        },
        ConstraintKind::Angle {
            mode,
            angle,
            sector,
        } => {
            let (Some(da), Some(db)) = (a.direction(), b.direction()) else {
                return Err("err_asm_angle_types");
            };
            let (a, b) = ((ba, v3(da)), (bb, v3(db)));
            Ok(vec![match mode {
                AngleMode::Angle => Relation::Cosine {
                    a,
                    b,
                    cos: geometric(angle, sector).cos(),
                },
                // The axis comes with the third element (`planar`).
                AngleMode::Planar => return Ok(Vec::new()),
                AngleMode::Parallel => Relation::Parallel { a, b, sign: None },
                AngleMode::Perpendicular => Relation::Cosine { a, b, cos: 0.0 },
            }])
        }
        ConstraintKind::Middle { orientation } => {
            asm_seats::on_middle(orientation, (ba, a), (bb, b))
        }
        ConstraintKind::Frame => asm_seats::on_frame((ba, a), (bb, b)),
        ConstraintKind::Fix { .. } | ConstraintKind::FixTogether => Ok(Vec::new()),
    }
}

/// Whether the elements suit the constraint (the dialog's check before
/// OK): the i18n key of why not.
pub fn suits(kind: &ConstraintKind, a: &Element, b: &Element) -> Result<(), &'static str> {
    suits_as(kind, None, a, b)
}

/// [`suits`] for a contact of round faces of kind `tangent`.
pub fn suits_as(
    kind: &ConstraintKind,
    tangent: Option<Tangent>,
    a: &Element,
    b: &Element,
) -> Result<(), &'static str> {
    relations(kind, tangent, 0, *a, 1, *b).map(|_| ())
}
