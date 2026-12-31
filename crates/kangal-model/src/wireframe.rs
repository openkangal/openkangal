// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wireframe of Surface Design (surfaces S1b,
//! docs/design/wireframe.md): Circle, Polyline, Intersection, Projection
//! and Boundary, geometry features whose result is a wire or points of
//! their own in a geometrical set, like Extract (open-bodies.md §6).
//!
//! Their inputs are references: a whole feature (`Reference::Plane(id)`:
//! a plane, a reference point or line, a sketch, a body, or another
//! geometry feature's sheet, wire or points), a face, edge or vertex by
//! topological name, a sketch element or a part of an axis system. Every
//! edge or point of a result is named like an Extract's: element `i` of
//! the result is `Feature\Extracted.i` ([`crate::extract::element_name`]).

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::extract::element_name;
use crate::naming::SubRef;
use crate::reference::{frame_geometry, PartGeometry, Resolved};
use crate::sketch::SketchEntity;
use glam::DVec3;
use kangal_kernel::body as kbody;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::curve::{Circle, Curve, Line};
use kangal_kernel::geom::Plane;
use kangal_kernel::wireframe::{self as kw, Piece, Target, WireError};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use std::sync::Arc;

pub use crate::surface_sweep::BodyOf;

/// How a Circle is defined (the Circle types).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CircleMode {
    /// A centre, a support plane and a radius.
    #[default]
    CenterRadius,
    /// A centre, a support plane and a point the circle passes through.
    CenterPoint,
    /// Through three points (the arc runs from the first through the
    /// second to the third).
    ThreePoints,
    /// Touching two elements, with a radius. An element is a curve the
    /// circle is tangent to or a point it goes through.
    TwoElements,
    /// Touching three elements.
    ThreeElements,
    /// About a centre, touching an element.
    CenterElement,
}

impl CircleMode {
    pub const ALL: [CircleMode; 6] = [
        CircleMode::CenterRadius,
        CircleMode::CenterPoint,
        CircleMode::ThreePoints,
        CircleMode::TwoElements,
        CircleMode::ThreeElements,
        CircleMode::CenterElement,
    ];

    /// How many elements the circle touches (`WireCircle::elements`).
    pub fn touched(self) -> usize {
        match self {
            CircleMode::TwoElements => 2,
            CircleMode::ThreeElements => 3,
            CircleMode::CenterElement => 1,
            _ => 0,
        }
    }
}

/// A Circle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireCircle {
    pub mode: CircleMode,
    /// The centre (centre modes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<Reference>,
    /// The support plane (centre modes): the circle lies in the plane
    /// parallel to it through the centre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<Reference>,
    /// The point the circle passes through (Center and point), or the
    /// three points (Three points).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<Reference>,
    /// The radius (Center and radius), mm; parameter `Radius`.
    pub radius: f64,
    /// A whole circle; otherwise an arc.
    pub whole: bool,
    /// The arc's start and end angles (centre modes), radians, measured
    /// in the support plane from its first axis (Center and point: from
    /// the point); parameters `StartAngle` and `EndAngle`.
    pub start: f64,
    pub end: f64,
    /// The curves and points the circle touches (the types with elements).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<Reference>,
    /// Which of the circles that touch the elements; counted round when
    /// there are fewer.
    #[serde(default, skip_serializing_if = "is_first")]
    pub solution: u32,
    /// Between two touching points: the other part of the circle.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub other_part: bool,
}

fn is_first(solution: &u32) -> bool {
    *solution == 0
}

impl WireCircle {
    pub fn new(mode: CircleMode) -> WireCircle {
        WireCircle {
            mode,
            center: None,
            support: None,
            points: Vec::new(),
            radius: 10.0,
            whole: true,
            start: 0.0,
            end: std::f64::consts::PI,
            elements: Vec::new(),
            solution: 0,
            other_part: false,
        }
    }

    fn inputs(&self) -> impl Iterator<Item = &Reference> {
        self.center
            .iter()
            .chain(self.support.iter())
            .chain(self.points.iter())
            .chain(self.elements.iter())
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.inputs().flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.center
            .iter_mut()
            .chain(self.support.iter_mut())
            .chain(self.points.iter_mut())
            .chain(self.elements.iter_mut())
    }
}

/// A Polyline: through points in order, with a radius at every corner (0:
/// sharp), closed or open.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Polyline {
    pub points: Vec<Reference>,
    /// The corner radius, mm; parameter `Radius`.
    pub radius: f64,
    pub closed: bool,
    /// Corners with a radius of their own (radius per point): the
    /// others take `radius`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corners: Vec<CornerRadius>,
}

/// The radius at one corner of a Polyline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CornerRadius {
    /// The corner's point: its index in `points`, from 0.
    pub point: usize,
    /// mm; 0 is a sharp corner.
    pub radius: f64,
}

impl Polyline {
    /// The radius at every point, in order: its own where it has one, else
    /// the polyline's.
    pub fn radii(&self) -> Vec<f64> {
        let mut out = vec![self.radius; self.points.len()];
        for c in &self.corners {
            if let Some(r) = out.get_mut(c.point) {
                *r = c.radius;
            }
        }
        out
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.points.iter().flat_map(|r| r.features())
    }
}

/// An Intersection: of two elements, each a surface (a sheet, a solid's skin, a
/// face, a plane) or a curve (a wire, an edge, a line, a sketch). Surfaces give
/// curves (or points where they only touch); a curve and a surface give points.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Intersection {
    pub first: Reference,
    pub second: Reference,
    /// The element, a straight line, is taken as endless (Extend linear
    /// support for intersection).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub extend_first: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub extend_second: bool,
    /// Two lines that pass each other give the middle of the shortest way
    /// between them (Intersect non coplanar line segments).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub passing: bool,
    /// Of a body and a surface the area of the one inside the other, not
    /// its outline.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub area: bool,
}

impl Intersection {
    pub fn new(first: Reference, second: Reference) -> Intersection {
        Intersection {
            first,
            second,
            extend_first: false,
            extend_second: false,
            passing: false,
            area: false,
        }
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.first
            .features()
            .into_iter()
            .chain(self.second.features())
    }
}

/// A Projection: points or curves projected onto a support (a sheet, a face, a
/// plane), normal to it or along a direction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Projection {
    pub projected: Vec<Reference>,
    pub support: Reference,
    /// Along this direction (a line, an edge, a plane's normal, an axis);
    /// `None`: normal to the support.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Reference>,
    /// Of several runs a curve gives only the nearest (Nearest
    /// solution).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nearest: bool,
    /// Corners are taken out within this (Smoothing), mm; 0: none.
    /// Parameter `Deviation`.
    #[serde(default, skip_serializing_if = "crate::gsd_surface::is_zero")]
    pub smooth: f64,
    /// Jumps of curvature are taken out too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub smooth_curvature: bool,
}

impl Projection {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.projected
            .iter()
            .chain(std::iter::once(&self.support))
            .chain(self.direction.iter())
            .flat_map(|r| r.features())
    }
}

/// How far a Boundary or an Extract goes from what was picked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Propagation {
    /// Only what was picked.
    #[default]
    None,
    /// On through connected elements (point continuity).
    Point,
    /// On while they continue tangentially.
    Tangent,
    /// The whole boundary (Boundary only).
    Complete,
}

/// A Boundary: free edges of a sheet. `from` is the sheet (a whole feature or
/// one of its faces: the complete boundary) or one of its free edges (the edge
/// and what `propagation` adds).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Boundary {
    pub from: Reference,
    pub propagation: Propagation,
    /// Up to two points: only the part of the boundary between them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<Reference>,
    /// The other part.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub other_part: bool,
}

impl Boundary {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let all = std::iter::once(&self.from).chain(&self.limits);
        all.flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        std::iter::once(&mut self.from).chain(&mut self.limits)
    }
}

/// What references stand for in space.
#[derive(Default)]
pub struct Geo {
    /// Faces of bodies (whole sheets and skins, or single faces).
    pub faces: Vec<(Arc<Body>, usize)>,
    pub planes: Vec<Plane>,
    pub curves: Vec<Piece>,
    pub points: Vec<DVec3>,
}

impl Geo {
    pub(crate) fn targets(&self) -> Vec<Target<'_>> {
        self.faces
            .iter()
            .map(|(b, f)| Target::Face(&b.solid, *f))
            .chain(self.planes.iter().map(|p| Target::Plane(*p)))
            .collect()
    }

    #[doc(hidden)]
    pub fn has_surfaces(&self) -> bool {
        !self.faces.is_empty() || !self.planes.is_empty()
    }
}

/// The curve of a sketch element on the sketch plane (`None` for a point).
pub fn lift(plane: &Plane, curve: &SketchEntity) -> Option<Piece> {
    let at = |p| plane.point(p, 0.0);
    let circle = |center, radius| Circle {
        center: at(center),
        x: plane.x,
        y: plane.y,
        radius,
    };
    let angle = |c: glam::DVec2, p: glam::DVec2| (p - c).y.atan2((p - c).x);
    Some(match curve {
        SketchEntity::Line { a, b } => {
            let (a, b) = (at(*a), at(*b));
            (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
        }
        SketchEntity::Circle { center, radius } => {
            (Curve::Circle(circle(*center, *radius)), [0.0, TAU])
        }
        SketchEntity::Arc { center, start, end } => {
            let t0 = angle(*center, *start);
            let mut t1 = angle(*center, *end);
            while t1 <= t0 {
                t1 += TAU;
            }
            (
                Curve::Circle(circle(*center, start.distance(*center))),
                [t0, t1],
            )
        }
        SketchEntity::Point { .. } => return None,
        spline @ (SketchEntity::Spline { .. } | SketchEntity::Ellipse { .. }) => {
            let b = spline.exact_curve()?.lift(at);
            let dom = b.domain();
            (Curve::Bspline(Arc::new(b)), dom)
        }
    })
}

/// The pieces of a wire body's edges, in order.
fn wire_pieces(body: &Body) -> Vec<Piece> {
    body.solid
        .edges
        .iter()
        .map(|e| (e.curve.clone(), [e.t0, e.t1]))
        .collect()
}

/// What `r` stands for, added to `geo`.
pub fn gather(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
    geo: &mut Geo,
) -> Result<(), Failure> {
    match r {
        Reference::Plane(id) => {
            let id = *id;
            if let Some(plane) = doc.plane(id) {
                geo.planes.push(plane);
                return Ok(());
            }
            let kind = &doc.feature(id).ok_or("err_ref_missing")?.kind;
            if kind.is_reference_element() {
                match crate::reference::feature_geometry(doc, built, id)? {
                    Resolved::Point(p) => geo.points.push(p),
                    Resolved::Line { start, end } => {
                        geo.curves.push((
                            Curve::Line(Line::through(start, end)),
                            [0.0, start.distance(end)],
                        ));
                    }
                    Resolved::Plane(p) => geo.planes.push(p),
                    Resolved::Frame { .. } => return Err("err_gsd_input".into()),
                }
                return Ok(());
            }
            if let Some(sketch) = doc.sketch(id) {
                let plane =
                    crate::build::profile_plane(doc, built, id).map_err(|_| "err_upstream")?;
                let before = geo.curves.len() + geo.points.len();
                for e in sketch.profile_elements() {
                    match lift(&plane, &e.curve) {
                        Some(piece) => geo.curves.push(piece),
                        None => {
                            if let SketchEntity::Point { p } = e.curve {
                                geo.points.push(plane.point(p, 0.0));
                            }
                        }
                    }
                }
                if geo.curves.len() + geo.points.len() == before {
                    return Err("err_ref_sketch_no_curve".into());
                }
                return Ok(());
            }
            let body = body_of(id).ok_or("err_upstream")?;
            match body.solid.kind() {
                Some(BodyKind::Solid | BodyKind::Sheet) => {
                    for f in 0..body.solid.faces.len() {
                        geo.faces.push((body.clone(), f));
                    }
                }
                Some(BodyKind::Wire) => geo.curves.extend(wire_pieces(&body)),
                Some(BodyKind::Point) => geo.points.extend(body.solid.vertices.iter().copied()),
                None => return Err("err_gsd_input".into()),
            }
            Ok(())
        }
        Reference::Sub(name) => {
            let owner = *r.features().last().ok_or("err_ref_missing")?;
            let body = body_of(owner).ok_or("err_upstream")?;
            match body.resolve(name)? {
                SubRef::Face(f) => geo.faces.push((body.clone(), f)),
                SubRef::Edge(e) => {
                    let e = &body.solid.edges[e];
                    geo.curves.push((e.curve.clone(), [e.t0, e.t1]));
                }
                SubRef::Vertex(v) => geo.points.push(body.solid.vertices[v]),
            }
            Ok(())
        }
        Reference::Element { sketch, element } => {
            let plane =
                crate::build::profile_plane(doc, built, *sketch).map_err(|_| "err_upstream")?;
            let e = doc
                .sketch(*sketch)
                .and_then(|s| s.element(*element))
                .ok_or("err_ref_missing")?;
            match lift(&plane, &e.curve) {
                Some(piece) => geo.curves.push(piece),
                None => {
                    if let SketchEntity::Point { p } = e.curve {
                        geo.points.push(plane.point(p, 0.0));
                    }
                }
            }
            Ok(())
        }
        Reference::Frame(frame) => {
            match frame_geometry(doc, built, *frame)? {
                PartGeometry::Point(p) => geo.points.push(p),
                PartGeometry::Plane(p) => geo.planes.push(p),
                PartGeometry::Axis(..) => return Err("err_gsd_input".into()),
            }
            Ok(())
        }
    }
}

pub(crate) fn gather_all<'r>(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    refs: impl IntoIterator<Item = &'r Reference>,
) -> Result<Geo, Failure> {
    let mut geo = Geo::default();
    for r in refs {
        gather(doc, built, body_of, r, &mut geo)?;
    }
    Ok(geo)
}

/// One point a reference stands for.
#[doc(hidden)]
pub fn point(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<DVec3, Failure> {
    let geo = gather_all(doc, built, body_of, [r])?;
    match (
        geo.points.as_slice(),
        geo.curves.is_empty() && !geo.has_surfaces(),
    ) {
        ([p], true) => Ok(*p),
        _ => Err("err_ref_not_point".into()),
    }
}

/// The plane a reference stands for (a plane or a planar face).
#[doc(hidden)]
pub fn plane(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<Plane, Failure> {
    let geo = gather_all(doc, built, body_of, [r])?;
    if let ([p], []) = (geo.planes.as_slice(), geo.faces.as_slice()) {
        return Ok(*p);
    }
    if let ([], [(body, f)]) = (geo.planes.as_slice(), geo.faces.as_slice()) {
        if let Some(p) = body.solid.faces[*f].plane() {
            return Ok(p);
        }
    }
    Err("err_ref_no_plane".into())
}

pub use crate::wireframe_meet::intersection;

/// A kernel failure as the feature's message.
pub(crate) fn failed(e: WireError) -> Failure {
    match e {
        WireError::NoResult => "err_gsd_no_result".into(),
        WireError::Beside { by } => Failure {
            key: "err_gsd_no_result",
            detail: Some(Detail::raw(format!(
                "the curve falls beside the surface, {by:.3} mm outside of its border at the \
                 nearest. Project it along a direction, or onto a longer surface"
            ))),
        },
        WireError::Coincident => "err_gsd_isect_surface".into(),
        WireError::Unbounded => "err_gsd_isect_unbounded".into(),
        WireError::Empty => "err_gsd_input".into(),
        WireError::NoBoundary => "err_gsd_boundary_none".into(),
        WireError::NotFree { .. } => "err_gsd_boundary_not_free".into(),
        WireError::RadiusTooLarge { vertex } => Failure {
            key: "err_gsd_polyline_radius",
            detail: Some(Detail::raw(format!("{}", vertex + 1))),
        },
        WireError::PointsCoincide { index } => Failure {
            key: "err_gsd_polyline_coincide",
            detail: Some(Detail::raw(format!("{}", index + 1))),
        },
        other => Failure {
            key: "err_gsd_failed",
            detail: Some(Detail::raw(other.to_string())),
        },
    }
}

/// The wire of `pieces` named for `feature`.
pub(crate) fn wire_body(feature: FeatureId, pieces: &[Piece]) -> Result<Body, Failure> {
    let solid = kbody::wire(pieces).map_err(|e| Failure {
        key: "err_gsd_failed",
        detail: Some(Detail::raw(e.to_string())),
    })?;
    let lone = (0..solid.edges.len())
        .map(|i| (SubRef::Edge(i), element_name(feature, i)))
        .collect();
    Ok(Body::with_lone(solid, lone))
}

/// The curves or points of a sketch, a reference Line or a reference Point
/// (`id`) as a wire or point body named for it: an input of Join, the
/// transformations, Invert and Disassemble, which are taken as any other
/// curve or point. `None` for any other feature.
pub fn element_body(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    id: FeatureId,
) -> Option<Result<Body, Failure>> {
    let kind = &doc.feature(id)?.kind;
    let fits = matches!(
        kind,
        FeatureKind::Sketch(_) | FeatureKind::RefLine(_) | FeatureKind::RefPoint(_)
    );
    if !fits {
        return None;
    }
    let mut geo = Geo::default();
    Some(
        gather(doc, built, body_of, &Reference::Plane(id), &mut geo).and_then(|()| {
            if !geo.curves.is_empty() {
                wire_body(id, &geo.curves)
            } else if !geo.points.is_empty() {
                point_body(id, &geo.points)
            } else {
                Err("err_gsd_op_input".into())
            }
        }),
    )
}

/// One curve of a sketch as a wire body named for that element.
pub fn sketch_element_body(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    sketch: FeatureId,
    element: crate::sketch::ElementId,
) -> Result<Body, Failure> {
    let mut geo = Geo::default();
    let r = Reference::Element { sketch, element };
    gather(doc, built, body_of, &r, &mut geo)?;
    let solid = match geo.curves.as_slice() {
        [] => return Err("err_gsd_op_input".into()),
        pieces => wire_body(sketch, pieces)?.solid,
    };
    // Element ids begin at 1, as the numbers in these names do.
    let name = element_name(sketch, element.0.saturating_sub(1) as usize);
    Ok(Body::with_lone(solid, vec![(SubRef::Edge(0), name)]))
}

/// The point body of `points` named for `feature`.
pub(crate) fn point_body(feature: FeatureId, points: &[DVec3]) -> Result<Body, Failure> {
    let solid = kbody::point_body(points).map_err(|e| Failure {
        key: "err_gsd_failed",
        detail: Some(Detail::raw(e.to_string())),
    })?;
    let lone = (0..points.len())
        .map(|i| (SubRef::Vertex(i), element_name(feature, i)))
        .collect();
    Ok(Body::with_lone(solid, lone))
}

/// The circle (and its parameter range) a Circle makes.
pub fn circle_piece(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    def: &WireCircle,
) -> Result<Piece, Failure> {
    let pt = |r: &Reference| point(doc, built, body_of, r);
    if !def.start.is_finite() || !def.end.is_finite() || !def.radius.is_finite() {
        return Err("err_bad_value".into());
    }
    if def.mode.touched() > 0 {
        return crate::circle_touching::piece(doc, built, body_of, def);
    }
    let (circle, from) = match def.mode {
        CircleMode::CenterRadius | CircleMode::CenterPoint => {
            let center = def.center.as_ref().ok_or("err_gsd_circle_center")?;
            let support = def.support.as_ref().ok_or("err_gsd_circle_support")?;
            let (c, sp) = (pt(center)?, plane(doc, built, body_of, support)?);
            let n = sp.normal();
            let (radius, x) = match def.mode {
                CircleMode::CenterRadius => (def.radius, sp.x),
                _ => {
                    let p = pt(def.points.first().ok_or("err_gsd_circle_point")?)?;
                    let d = (p - c).reject_from_normalized(n);
                    (d.length(), d.normalize_or_zero())
                }
            };
            if radius <= kangal_kernel::tol::LINEAR || x == DVec3::ZERO {
                return Err("err_gsd_circle_radius".into());
            }
            let circle = Circle {
                center: c,
                x,
                y: n.cross(x),
                radius,
            };
            (circle, None)
        }
        _ => {
            let [a, b, c] = def.points.as_slice() else {
                return Err("err_gsd_circle_points".into());
            };
            let (a, b, c) = (pt(a)?, pt(b)?, pt(c)?);
            let circle = kw::circle_through(a, b, c).ok_or("err_gsd_circle_line")?;
            (circle, Some((b, c)))
        }
    };
    if def.whole {
        return Ok((Curve::Circle(circle), [0.0, TAU]));
    }
    let (t0, t1) = match from {
        // From the first point (angle 0) through the second to the third.
        Some((b, c)) => return Ok(arc_through(&circle, b, c)),
        None => {
            let mut t1 = def.end;
            while t1 <= def.start {
                t1 += TAU;
            }
            (def.start, t1)
        }
    };
    if t1 - t0 >= TAU - 1e-12 || t1 - t0 <= 1e-12 {
        return Err("err_gsd_circle_angles".into());
    }
    Ok((Curve::Circle(circle), [t0, t1]))
}

/// The angle of `p` about the circle, from its first axis, in `[0, 2 pi)`.
pub(crate) fn angle_on(circle: &Circle, p: DVec3) -> f64 {
    let d = p - circle.center;
    let t = d.dot(circle.y).atan2(d.dot(circle.x));
    if t < 0.0 {
        t + TAU
    } else {
        t
    }
}

/// The arc from the circle's first axis through `b` to `c`.
pub(crate) fn arc_through(circle: &Circle, b: DVec3, c: DVec3) -> Piece {
    if angle_on(circle, b) < angle_on(circle, c) {
        return (Curve::Circle(*circle), [0.0, angle_on(circle, c)]);
    }
    // The second point is on the other way round: run backwards by flipping
    // the frame.
    let flipped = Circle {
        y: -circle.y,
        ..*circle
    };
    (Curve::Circle(flipped), [0.0, angle_on(&flipped, c)])
}

/// The wire a Circle makes.
pub fn circle(
    doc: &Document,
    built: &Build,
    def: &WireCircle,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let piece = circle_piece(doc, built, body_of, def)?;
    wire_body(feature, &[piece])
}

/// The wire a Polyline makes.
pub fn polyline(
    doc: &Document,
    built: &Build,
    def: &Polyline,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    if def.points.len() < 2 {
        return Err("err_gsd_polyline_points".into());
    }
    let points = def
        .points
        .iter()
        .map(|r| point(doc, built, body_of, r))
        .collect::<Result<Vec<_>, _>>()?;
    let radii = def.radii();
    if radii.iter().any(|r| r.is_nan() || *r < 0.0) {
        return Err("err_bad_value".into());
    }
    let pieces = kw::polyline(&points, &radii, def.closed).map_err(failed)?;
    wire_body(feature, &pieces)
}

/// The wire or points a Projection makes.
pub fn projection(
    doc: &Document,
    built: &Build,
    def: &Projection,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    if def.projected.is_empty() {
        return Err("err_gsd_project_none".into());
    }
    let what = gather_all(doc, built, body_of, &def.projected)?;
    let onto = gather_all(doc, built, body_of, [&def.support])?;
    if !onto.has_surfaces() || !onto.curves.is_empty() || !onto.points.is_empty() {
        return Err("err_gsd_project_support".into());
    }
    if what.has_surfaces() || (!what.curves.is_empty() && !what.points.is_empty()) {
        return Err("err_gsd_project_mixed".into());
    }
    let dir = match &def.direction {
        None => None,
        Some(r) => {
            let body = match r {
                Reference::Sub(_) => r.features().last().and_then(|&f| body_of(f)),
                _ => None,
            };
            let g = crate::transformation::resolve(
                doc,
                built,
                body.as_deref(),
                doc.feature(feature).map(|_| feature),
                r,
            )?;
            Some(g.direction().ok_or("err_ref_not_direction")?)
        }
    };
    let targets = onto.targets();
    if !what.points.is_empty() {
        let mut out = Vec::new();
        for p in &what.points {
            let q = kw::project_point(*p, &targets, dir).map_err(failed)?;
            out.push(q.ok_or("err_gsd_no_result")?);
        }
        return point_body(feature, &out);
    }
    let mut pieces = Vec::new();
    for piece in &what.curves {
        let made = kw::project_curve(piece, &targets, dir).map_err(failed)?;
        pieces.extend(if def.nearest {
            crate::wireframe_nearest::nearest_run(made, piece)
        } else {
            made
        });
    }
    if def.smooth != 0.0 {
        let options = kangal_kernel::gsd_wire::smooth::SmoothOptions {
            deviation: def.smooth,
            curvature: def.smooth_curvature,
            sharpest: None,
        };
        let flat = matches!(targets[..], [Target::Plane(_)]);
        pieces = crate::wireframe_smooth::smoothed(&pieces, &options, &targets, flat)?;
    }
    wire_body(feature, &pieces)
}

/// The wire a Boundary makes.
pub fn boundary(
    doc: &Document,
    built: &Build,
    def: &Boundary,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let (body, from) = match &def.from {
        Reference::Plane(id) => {
            if doc.feature(*id).is_none_or(|f| {
                !f.kind.is_geometry_feature() && !matches!(f.kind, FeatureKind::Body)
            }) {
                return Err("err_gsd_boundary_input".into());
            }
            (body_of(*id).ok_or("err_upstream")?, None)
        }
        r @ Reference::Sub(name) => {
            let owner = *r.features().last().ok_or("err_ref_missing")?;
            let body = body_of(owner).ok_or("err_upstream")?;
            match body.resolve(name)? {
                SubRef::Face(_) => (body, None),
                SubRef::Edge(e) => (body, Some(e)),
                SubRef::Vertex(_) => return Err("err_gsd_boundary_input".into()),
            }
        }
        _ => return Err("err_gsd_boundary_input".into()),
    };
    let edges = match (from, def.propagation) {
        (None, _) | (Some(_), Propagation::Complete) => kw::boundary(&body.solid, None, false),
        (Some(e), Propagation::None) => kw::boundary(&body.solid, Some(e), false).map(|_| vec![e]),
        (Some(e), Propagation::Point) => kw::boundary(&body.solid, Some(e), false),
        (Some(e), Propagation::Tangent) => kw::boundary(&body.solid, Some(e), true),
    }
    .map_err(failed)?;
    let pieces: Vec<Piece> = edges
        .iter()
        .map(|&e| {
            let e = &body.solid.edges[e];
            (e.curve.clone(), [e.t0, e.t1])
        })
        .collect();
    if def.limits.is_empty() {
        return wire_body(feature, &pieces);
    }
    let points = (def.limits.iter())
        .map(|r| point(doc, built, body_of, r))
        .collect::<Result<Vec<_>, _>>()?;
    let kept = kangal_kernel::gsd_wire::between::between(&pieces, &points, def.other_part);
    let kept = kept.map_err(|e| match e {
        kangal_kernel::gsd_wire::GsdWireError::BadValue(_) => {
            Failure::from("err_boundary_two_points")
        }
        _ => Failure::from("err_gsd_no_result"),
    })?;
    wire_body(feature, &kept)
}

/// The edges or faces an Extract copies after propagation: `picked` and
/// what `propagation` adds; `turn` is the angle (radians) up to which edges
/// or faces continue each other tangentially.
pub fn propagate(
    solid: &kangal_kernel::brep::Solid,
    picked: &[SubRef],
    propagation: Propagation,
    turn: f64,
) -> Vec<SubRef> {
    match (picked.first(), propagation) {
        (_, Propagation::None) | (None, _) => picked.to_vec(),
        (Some(SubRef::Edge(_)), p) => {
            let seeds: Vec<usize> = picked
                .iter()
                .filter_map(|s| match s {
                    SubRef::Edge(e) => Some(*e),
                    _ => None,
                })
                .collect();
            kw::chain_turning(
                solid,
                &seeds,
                None,
                (p == Propagation::Tangent).then_some(turn),
            )
            .into_iter()
            .map(SubRef::Edge)
            .collect()
        }
        (Some(SubRef::Face(_)), p) => {
            let seeds: Vec<usize> = picked
                .iter()
                .filter_map(|s| match s {
                    SubRef::Face(f) => Some(*f),
                    _ => None,
                })
                .collect();
            let faces = if p == Propagation::Tangent {
                kw::faces_turning(solid, &seeds, turn)
            } else {
                connected_faces(solid, &seeds)
            };
            faces.into_iter().map(SubRef::Face).collect()
        }
        (Some(SubRef::Vertex(_)), _) => picked.to_vec(),
    }
}

/// The faces joined to `seeds` through shared edges.
fn connected_faces(solid: &kangal_kernel::brep::Solid, seeds: &[usize]) -> Vec<usize> {
    let mut out: Vec<usize> = seeds.to_vec();
    let mut k = 0;
    while k < out.len() {
        let f = out[k];
        for ce in solid.faces[f].loops.iter().flatten() {
            for g in solid.edge_faces(ce.edge) {
                if !out.contains(&g) {
                    out.push(g);
                }
            }
        }
        k += 1;
    }
    out
}

/// Does `item` stand for geometry a wireframe box can take (the broad
/// `SelFilter::Wireframe`; each box checks what it needs on the pick)?
pub fn accepts(cx: &dyn crate::command::ModelCx, item: &crate::command::SelItem) -> bool {
    if let crate::command::SelItem::Element { sketch, .. } = item {
        if cx.active_sketch() == Some(*sketch) {
            return false;
        }
    }
    let Some(r) = crate::transformation::reference_of(item) else {
        return false;
    };
    // A Law has no geometry but is an input (Parallel Curve).
    if matches!(r, Reference::Plane(id)
        if cx.doc().feature(id).is_some_and(|f| matches!(f.kind, FeatureKind::Law(_))))
    {
        return true;
    }
    // A mesh has no curves or faces: Intersection and what works on a mesh
    // take it.
    if crate::mesh_tools::section::mesh_of(cx.doc(), cx.build(), &r).is_some() {
        return true;
    }
    let body = crate::reference::final_body(cx.build());
    let mut geo = Geo::default();
    // An axis system is an input too (the Sphere's); the boxes check the
    // rest.
    gather(cx.doc(), cx.build(), &body, &r, &mut geo).is_ok()
        || matches!(r, Reference::Plane(_))
            && crate::gsd_primitive::axis_system_axes(cx.doc(), cx.build(), &r).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;

    #[test]
    fn sketch_arcs_lift_counter_clockwise_onto_the_plane() {
        let plane = Plane::XY;
        let arc = SketchEntity::Arc {
            center: DVec2::ZERO,
            start: DVec2::new(10.0, 0.0),
            end: DVec2::new(0.0, 10.0),
        };
        let (c, r) = lift(&plane, &arc).unwrap();
        assert!((r[1] - r[0] - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!(c.eval(r[1]).distance(DVec3::new(0.0, 10.0, 0.0)) < 1e-12);
    }
}
