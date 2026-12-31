// SPDX-License-Identifier: AGPL-3.0-or-later
//! The resolver: a reference to the point, line, plane or curve it names.

use super::curve_item::{chain_length, chained, CurveItem};
use super::planes::angle_on;
use super::{feature_geometry, frame_geometry, Item, PartGeometry, Resolved, Resolver, EPS};
use crate::build;
use crate::doc::{FeatureKind, Reference};
use crate::naming::SubRef;
use crate::sketch::SketchEntity;
use glam::DVec3;
use kangal_kernel::brep::{Face, Surface};
use kangal_kernel::curve::{Circle, Curve};
use kangal_kernel::geom::Plane;
use std::f64::consts::TAU;

impl Resolver<'_> {
    pub(super) fn item(&self, reference: &Reference) -> Result<Item, &'static str> {
        match reference {
            Reference::Plane(id)
                if self
                    .doc
                    .feature(*id)
                    .is_some_and(|f| f.kind.is_geometry_feature()) =>
            {
                // A whole wire or point result (S1b): one point, one line or
                // circle, or a chain.
                let body = (self.body)(*id).ok_or("err_upstream")?;
                let s = &body.solid;
                Ok(match s.kind() {
                    Some(kangal_kernel::brep::BodyKind::Point) if s.vertices.len() == 1 => {
                        Item::Point(s.vertices[0])
                    }
                    Some(kangal_kernel::brep::BodyKind::Wire) => {
                        let pieces: Vec<_> = s
                            .edges
                            .iter()
                            .map(|e| (e.curve.clone(), [e.t0, e.t1]))
                            .collect();
                        match (pieces.as_slice(), &s.edges[..]) {
                            ([(Curve::Line(_), _)], [e]) => {
                                Item::Segment(e.eval(e.t0), e.eval(e.t1))
                            }
                            ([(Curve::Circle(c), _)], [e]) => Item::Arc {
                                circle: *c,
                                t0: e.t0,
                                t1: e.t1,
                            },
                            _ if chained(&pieces) => Item::Curve(pieces),
                            _ => Item::Other,
                        }
                    }
                    _ => Item::Other,
                })
            }
            Reference::Plane(id) => Ok(match feature_geometry(self.doc, self.built, *id)? {
                Resolved::Point(p) => Item::Point(p),
                Resolved::Line { start, end } => Item::Segment(start, end),
                Resolved::Plane(p) => Item::Plane(p),
                Resolved::Frame { .. } => Item::Other,
            }),
            Reference::Frame(frame) => Ok(match frame_geometry(self.doc, self.built, *frame)? {
                PartGeometry::Point(p) => Item::Point(p),
                PartGeometry::Axis(o, d) => Item::Axis(o, d),
                PartGeometry::Plane(p) => Item::Plane(p),
            }),
            Reference::Sub(name) => {
                let owner = reference
                    .features()
                    .last()
                    .copied()
                    .ok_or("err_ref_missing")?;
                let body = (self.body)(owner).ok_or("err_upstream")?;
                let solid = &body.solid;
                Ok(match body.resolve(name)? {
                    SubRef::Vertex(v) => Item::Point(solid.vertices[v]),
                    SubRef::Edge(e) => {
                        let e = &solid.edges[e];
                        match &e.curve {
                            Curve::Line(_) => Item::Segment(e.eval(e.t0), e.eval(e.t1)),
                            Curve::Circle(c) => Item::Arc {
                                circle: *c,
                                t0: e.t0,
                                t1: e.t1,
                            },
                            curve => Item::Curve(vec![(curve.clone(), [e.t0, e.t1])]),
                        }
                    }
                    SubRef::Face(f) => match solid.faces[f].surface {
                        Surface::Plane(_) => {
                            solid.faces[f].plane().map_or(Item::Other, Item::Plane)
                        }
                        Surface::Cylinder(c) => Item::Axis(c.frame.origin, c.frame.z),
                        Surface::Cone(c) => Item::Axis(c.frame.origin, c.frame.z),
                        Surface::Sphere(s) => Item::Sphere(s.frame.origin),
                        _ => Item::Other,
                    },
                })
            }
            Reference::Element { sketch, element } => {
                let plane = build::profile_plane(self.doc, self.built, *sketch)?;
                let curve = self
                    .doc
                    .sketch(*sketch)
                    .and_then(|s| s.element(*element))
                    .ok_or("err_ref_missing")?
                    .curve
                    .clone();
                let circle = |center, radius| Circle {
                    center: plane.point(center, 0.0),
                    x: plane.x,
                    y: plane.y,
                    radius,
                };
                Ok(match curve {
                    SketchEntity::Line { a, b } => {
                        Item::Segment(plane.point(a, 0.0), plane.point(b, 0.0))
                    }
                    SketchEntity::Point { p } => Item::Point(plane.point(p, 0.0)),
                    SketchEntity::Spline { .. } | SketchEntity::Ellipse { .. } => {
                        return Err("err_ref_not_curve")
                    }
                    SketchEntity::Circle { center, radius } => Item::Arc {
                        circle: circle(center, radius),
                        t0: 0.0,
                        t1: TAU,
                    },
                    SketchEntity::Arc { center, start, end } => {
                        let c = circle(center, start.distance(center));
                        let t0 = angle_on(&c, plane.point(start, 0.0));
                        let mut t1 = angle_on(&c, plane.point(end, 0.0));
                        while t1 <= t0 {
                            t1 += TAU;
                        }
                        Item::Arc { circle: c, t0, t1 }
                    }
                })
            }
        }
    }

    /// The face `r` names when it is a curved face of a body; `None` for
    /// anything else (planes and planar faces among them).
    pub(super) fn curved_face(&self, r: &Reference) -> Result<Option<Face>, &'static str> {
        let Reference::Sub(name) = r else {
            return Ok(None);
        };
        let owner = r.features().last().copied().ok_or("err_ref_missing")?;
        let body = (self.body)(owner).ok_or("err_upstream")?;
        match body.resolve(name)? {
            SubRef::Face(f) if !matches!(body.solid.faces[f].surface, Surface::Plane(_)) => {
                Ok(Some(body.solid.faces[f].clone()))
            }
            SubRef::Face(_) => Ok(None),
            _ => Err("err_plane_tangent_surface"),
        }
    }

    pub(super) fn point(&self, r: &Reference) -> Result<DVec3, &'static str> {
        match self.item(r)? {
            Item::Point(p) => Ok(p),
            _ => Err("err_ref_not_point"),
        }
    }

    /// A straight line: its two ends (an axis: a point and one unit along it).
    pub(super) fn line(&self, r: &Reference) -> Result<(DVec3, DVec3), &'static str> {
        match self.item(r)? {
            Item::Segment(a, b) if a.distance(b) > EPS => Ok((a, b)),
            Item::Axis(o, d) => Ok((o, o + d)),
            _ => Err("err_ref_not_line"),
        }
    }

    pub(super) fn direction(&self, r: &Reference) -> Result<DVec3, &'static str> {
        match self.item(r)? {
            Item::Plane(p) => Ok(p.normal()),
            Item::Axis(_, d) => Ok(d),
            Item::Segment(a, b) => (b - a).try_normalize().ok_or("err_ref_not_direction"),
            _ => Err("err_ref_not_direction"),
        }
    }

    pub(super) fn plane(&self, r: &Reference) -> Result<Plane, &'static str> {
        match self.item(r)? {
            Item::Plane(p) => Ok(p),
            _ => Err("err_ref_no_plane"),
        }
    }

    /// A straight or circular curve of some length.
    pub(super) fn curve(&self, r: &Reference) -> Result<CurveItem, &'static str> {
        match self.item(r)? {
            Item::Segment(a, b) if a.distance(b) > EPS => Ok(CurveItem::Segment(a, b)),
            Item::Arc { circle, t0, t1 } if circle.radius * (t1 - t0) > EPS => {
                Ok(CurveItem::Arc { circle, t0, t1 })
            }
            Item::Curve(chain) if chained(&chain) && chain_length(&chain) > EPS => {
                Ok(CurveItem::Chain(chain))
            }
            _ => Err("err_ref_not_curve"),
        }
    }

    /// A point given as an optional reference, the model origin without.
    pub(super) fn point_or_origin(&self, r: &Option<Reference>) -> Result<DVec3, &'static str> {
        r.as_ref().map_or(Ok(DVec3::ZERO), |r| self.point(r))
    }

    /// What reference element `kind` is in space, or the i18n key of why
    /// it cannot be made.
    pub fn resolve(&self, kind: &FeatureKind) -> Result<Resolved, &'static str> {
        match kind {
            FeatureKind::RefPoint(def) => self.point_def(def).map(Resolved::Point),
            FeatureKind::RefLine(def) => self
                .line_def(def)
                .map(|(start, end)| Resolved::Line { start, end }),
            FeatureKind::RefPlane(def) => self.plane_def(def).map(Resolved::Plane),
            FeatureKind::AxisSystem(def) => self.axis_system(def),
            _ => Err("err_bool_input"),
        }
    }
}
