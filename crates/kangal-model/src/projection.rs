// SPDX-License-Identifier: AGPL-3.0-or-later
//! Project 3D Elements and Intersect 3D Elements: sketch elements that follow
//! 3D geometry (docs/design/sketch-projection.md).
//!
//! A linked element (`sketch::Link`) names its source by the stable names
//! the features use (`doc::Reference`): an edge, vertex or face of a body by
//! topological name, a reference point, line or plane by id. The update
//! recomputes its curve at the sketch's place in the update order ([`update`]),
//! looking the source up in the bodies as they are there; the solver keeps it
//! fixed. A source that cannot be found leaves the element where it was and
//! marks it broken; the sketch then reports the failure.

use crate::body::Body;
use crate::build::{self, Build};
use crate::doc::{Document, FeatureId, Reference};
use crate::naming::{FaceName, SubName, SubRef};
use crate::reference::Resolved;
use crate::sketch::{ElementId, LinkKind, Sketch, SketchEntity};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{Solid, Surface};
use kangal_kernel::curve::{Circle, Curve};
use kangal_kernel::geom::Plane;
use std::f64::consts::TAU;
use std::sync::Arc;

mod cut;
mod fit;
mod free_edge;
mod pieces;
mod silhouette;

/// Lengths below this are zero (mm).
const EPS: f64 = 1e-9;
/// How far (mm) a point may lie off the sketch plane and still count as in
/// it (snapping to the solid's edges).
const IN_PLANE: f64 = 1e-6;
/// `1 - |cos|` below this: two directions are parallel.
const PARALLEL: f64 = 1e-9;
/// Half the length of the line where a reference plane meets the sketch
/// plane, mm: the line is an infinite line (as usual), centred
/// on the point nearest the sketch origin.
pub const PLANE_LINE_HALF: f64 = crate::sketch::INFINITE_HALF;

/// Is `curve`, made by a link of `kind`, the line where a plane meets the
/// sketch plane: an infinite line?
pub fn is_plane_line(kind: LinkKind, curve: &SketchEntity) -> bool {
    match (kind, curve) {
        (LinkKind::Intersection, SketchEntity::Line { a, b }) => {
            a.distance(*b) >= 2.0 * PLANE_LINE_HALF * (1.0 - 1.0e-9)
        }
        _ => false,
    }
}

/// The bodies a source is looked up in: for a feature, the solid of the body
/// that holds its result, as it is at the sketch's place in the update order.
pub type Bodies<'a> = &'a dyn Fn(FeatureId) -> Option<Arc<Body>>;

/// What a source stands for in space.
enum Source {
    Point(DVec3),
    /// A straight line from the first point to the second; `bounded` for an
    /// edge (an intersection must lie on it), not for a reference line.
    Segment(DVec3, DVec3, bool),
    /// A circle or circular arc from `t0` to `t1`; `closed` for a full one.
    Arc {
        circle: Circle,
        t0: f64,
        t1: f64,
        closed: bool,
    },
    /// A 3D Spline by its points, which a sketch spline on a parallel
    /// plane reproduces exactly.
    Spline {
        points: Vec<DVec3>,
        closed: bool,
    },
    /// An edge of another kind from `t0` to `t1`; `closed` for a whole loop.
    Free {
        curve: Curve,
        t0: f64,
        t1: f64,
        closed: bool,
    },
    /// A 3D Spline with tangent directions.
    OtherCurve,
    Plane(Plane),
    /// A face of a body.
    Face(Arc<Body>, usize),
}

/// The feature whose body holds a named sub-element (the latest of the
/// features of its faces, as `reference::Resolver` reads it).
fn owner(source: &Reference) -> Option<FeatureId> {
    source.features().last().copied()
}

/// Looks the source up; `near` are points where the element was last
/// (they choose among the pieces of a split face when the piece numbers
/// changed, naming.md "Pieces of split faces").
fn source(
    doc: &Document,
    built: &Build,
    bodies: Bodies,
    r: &Reference,
    near: &[DVec3],
) -> Result<Source, &'static str> {
    if let Some(spline) = spline_source(doc, built, bodies, r)? {
        return Ok(spline);
    }
    match r {
        Reference::Plane(id) => Ok(match crate::reference::feature_geometry(doc, built, *id)? {
            Resolved::Point(p) => Source::Point(p),
            Resolved::Line { start, end } => Source::Segment(start, end, false),
            Resolved::Plane(p) => Source::Plane(p),
            Resolved::Frame { .. } => return Err("err_p3d_kind"),
        }),
        Reference::Sub(name) => {
            let body = bodies(owner(r).ok_or("err_ref_missing")?).ok_or("err_upstream")?;
            let at = |_: &Solid, _: SubRef| near.to_vec();
            let near = (!near.is_empty()).then_some(&at as crate::body::Near);
            Ok(match body.resolve_near(name, near)? {
                SubRef::Vertex(v) => Source::Point(body.solid.vertices[v]),
                SubRef::Edge(e) => edge_source(&body.solid, e),
                SubRef::Face(f) => Source::Face(body.clone(), f),
            })
        }
        Reference::Element { sketch, element } => sketch_source(doc, built, *sketch, *element),
        Reference::Frame(_) => Err("err_p3d_kind"),
    }
}

/// An element of another sketch, where that sketch stands in space. The
/// curve of a spline or an ellipse goes with its whole parameter range.
fn sketch_source(
    doc: &Document,
    built: &Build,
    sketch: FeatureId,
    element: ElementId,
) -> Result<Source, &'static str> {
    let plane = build::sketch_plane(doc, built, sketch)?;
    let e = doc
        .sketch(sketch)
        .and_then(|s| s.element(element))
        .ok_or("err_ref_missing")?;
    if e.infinite {
        let SketchEntity::Line { a, b } = e.curve else {
            return Err("err_p3d_kind");
        };
        return Ok(Source::Segment(
            plane.point(a, 0.0),
            plane.point(b, 0.0),
            false,
        ));
    }
    let circle = |center: DVec2, radius: f64| Circle {
        center: plane.point(center, 0.0),
        x: plane.x,
        y: plane.y,
        radius,
    };
    Ok(match &e.curve {
        SketchEntity::Point { p } => Source::Point(plane.point(*p, 0.0)),
        SketchEntity::Line { a, b } => {
            Source::Segment(plane.point(*a, 0.0), plane.point(*b, 0.0), true)
        }
        SketchEntity::Circle { center, radius } => Source::Arc {
            circle: circle(*center, *radius),
            t0: 0.0,
            t1: TAU,
            closed: true,
        },
        SketchEntity::Arc { center, start, end } => {
            let t0 = (*start - *center).to_angle();
            Source::Arc {
                circle: circle(*center, start.distance(*center)),
                t0,
                t1: t0 + kangal_kernel::profile::arc_sweep(*center, *start, *end),
                closed: false,
            }
        }
        curve @ (SketchEntity::Spline { .. } | SketchEntity::Ellipse { .. }) => {
            let flat = curve.exact_curve().ok_or("err_p3d_curve")?;
            let frame = kangal_kernel::geom::Frame {
                origin: plane.origin,
                x: plane.x,
                y: plane.y,
                z: plane.normal(),
            };
            let [t0, t1] = flat.domain();
            Source::Free {
                curve: Curve::Spline(kangal_kernel::spline::PlanarSpline::new(frame, flat)),
                t0,
                t1,
                closed: curve.is_closed_curve(),
            }
        }
    })
}

/// A 3D Spline (the feature, or its edge) without tangent directions at
/// inner points, as its points; `None` for anything else.
fn spline_source(
    doc: &Document,
    built: &Build,
    bodies: Bodies,
    r: &Reference,
) -> Result<Option<Source>, &'static str> {
    let id = match r {
        Reference::Plane(id) => Some(*id),
        Reference::Sub(_) => owner(r),
        _ => None,
    };
    let Some(crate::doc::FeatureKind::Spline(def)) =
        id.and_then(|id| doc.feature(id)).map(|f| &f.kind)
    else {
        return Ok(None);
    };
    if def.way != crate::spline_ways::SplineWay::Through
        || !def.tangents.is_empty()
        || def.start_tangent.is_some()
        || def.end_tangent.is_some()
    {
        return Ok(Some(Source::OtherCurve));
    }
    let (points, _) =
        crate::gsd_curve::spline_points(doc, built, def, bodies).map_err(|f| f.key)?;
    Ok(Some(Source::Spline {
        points,
        closed: def.closed,
    }))
}

fn edge_source(solid: &Solid, e: usize) -> Source {
    let edge = &solid.edges[e];
    match &edge.curve {
        Curve::Line(_) => Source::Segment(edge.eval(edge.t0), edge.eval(edge.t1), true),
        Curve::Circle(c) => Source::Arc {
            circle: *c,
            t0: edge.t0,
            t1: edge.t1,
            closed: edge.is_closed(),
        },
        curve => Source::Free {
            curve: curve.clone(),
            t0: edge.t0,
            t1: edge.t1,
            closed: edge.is_closed(),
        },
    }
}

/// The projection of a circle or arc onto the sketch plane: a circle or an arc
/// when it is parallel to the plane; an ellipse or elliptic arc when it is
/// tilted; a line when it stands edge-on.
#[doc(hidden)]
pub fn project_arc(
    plane: &Plane,
    circle: &Circle,
    t0: f64,
    t1: f64,
    closed: bool,
) -> Result<SketchEntity, &'static str> {
    let cos = circle.normal().dot(plane.normal());
    if 1.0 - cos.abs() > PARALLEL {
        return Ok(project_tilted(plane, circle, t0, t1, closed));
    }
    let center = plane.project(circle.center);
    if closed {
        return Ok(SketchEntity::Circle {
            center,
            radius: circle.radius,
        });
    }
    let (s, e) = (
        plane.project(circle.eval(t0)),
        plane.project(circle.eval(t1)),
    );
    // Counter-clockwise in the sketch: the circle's own direction when its
    // normal is the sketch's, the other way round otherwise.
    Ok(if cos > 0.0 {
        SketchEntity::Arc {
            center,
            start: s,
            end: e,
        }
    } else {
        SketchEntity::Arc {
            center,
            start: e,
            end: s,
        }
    })
}

/// A circle or arc not parallel to the sketch plane, projected.
fn project_tilted(plane: &Plane, circle: &Circle, t0: f64, t1: f64, closed: bool) -> SketchEntity {
    let radii = [circle.x * circle.radius, circle.y * circle.radius];
    project_conic(plane, circle.center, radii, [t0, t1], closed)
}

/// The curve `centre + x cos t + y sin t` (`x` and `y` the perpendicular
/// semi-axes of a circle or ellipse) from `t0` to `t1`, projected: the
/// projections of the two semi-axes are conjugate semi-diameters of
/// an ellipse, whose principal semi-axes are the square roots of the
/// eigenvalues of `M M^T` (`M` the two projected semi-axes as columns). The
/// major semi-axis is the longer, along the eigenvector of the larger
/// eigenvalue. Edge-on, the ellipse is flat: the line over the projected
/// points.
fn project_conic(
    plane: &Plane,
    centre: DVec3,
    [x, y]: [DVec3; 2],
    [t0, t1]: [f64; 2],
    closed: bool,
) -> SketchEntity {
    let flat = |w: DVec3| DVec2::new(w.dot(plane.x), w.dot(plane.y));
    let at = |t: f64| plane.project(centre + x * t.cos() + y * t.sin());
    let r = x.length().max(y.length());
    let (p, q) = (flat(x), flat(y));
    let (sxx, sxy, syy) = (
        p.x * p.x + q.x * q.x,
        p.x * p.y + q.x * q.y,
        p.y * p.y + q.y * q.y,
    );
    let mean = (sxx + syy) / 2.0;
    let spread = (((sxx - syy) / 2.0).powi(2) + sxy * sxy).sqrt();
    let a = (mean + spread).sqrt();
    let b = (mean - spread).max(0.0).sqrt();
    let u = DVec2::from_angle(0.5 * (2.0 * sxy).atan2(sxx - syy));
    let center = plane.project(centre);
    let (s, e) = (at(t0), at(t1));
    if b <= EDGE_ON * r.max(1.0) {
        // The extremes along the line: the ends, and the points of the arc
        // farthest along it (sampled finely, then on the exact line).
        let (lo, hi) = if closed {
            (-a, a)
        } else {
            (0..=512).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), k| {
                let t = t0 + (t1 - t0) * k as f64 / 512.0;
                let x = (at(t) - center).dot(u);
                (lo.min(x), hi.max(x))
            })
        };
        return SketchEntity::Line {
            a: center + u * lo,
            b: center + u * hi,
        };
    }
    let arc = (!closed).then(|| {
        // Counter-clockwise in the sketch, as for a circular arc.
        if x.cross(y).dot(plane.normal()) > 0.0 {
            [s, e]
        } else {
            [e, s]
        }
    });
    SketchEntity::Ellipse {
        center,
        major: u * a,
        minor: b,
        arc,
    }
}

/// How flat (minor over radius) a projected circle may be before it is a
/// line.
const EDGE_ON: f64 = 1.0e-9;

fn project(plane: &Plane, src: Source) -> Result<SketchEntity, &'static str> {
    match src {
        Source::Point(p) => Ok(SketchEntity::Point {
            p: plane.project(p),
        }),
        Source::Segment(a, b, _) => {
            let (a, b) = (plane.project(a), plane.project(b));
            // An edge along the normal projects to a point.
            Ok(if a.distance(b) <= crate::constrain::DEGENERATE_TOL {
                SketchEntity::Point { p: a }
            } else {
                SketchEntity::Line { a, b }
            })
        }
        Source::Arc {
            circle,
            t0,
            t1,
            closed,
        } => project_arc(plane, &circle, t0, t1, closed),
        Source::Spline { points, closed } => {
            // Projected onto a parallel plane the chord lengths, and so the
            // curve through the points, stay the same.
            let h: Vec<f64> = points.iter().map(|p| height(plane, *p)).collect();
            let size = points.iter().map(|p| p.length()).fold(1.0, f64::max);
            if h.iter().any(|x| (x - h[0]).abs() > 1e-9 * size) {
                return Err("err_p3d_curve");
            }
            Ok(SketchEntity::Spline {
                points: points.iter().map(|p| plane.project(*p)).collect(),
                closed,
                start_tangent: None,
                end_tangent: None,
                shape: Default::default(),
            })
        }
        Source::Free {
            curve,
            t0,
            t1,
            closed,
        } => free_edge::project(plane, &curve, [t0, t1], closed),
        Source::OtherCurve => Err("err_p3d_curve"),
        // Faces are taken as their boundary edges when picked.
        Source::Plane(_) | Source::Face(..) => Err("err_p3d_kind"),
    }
}

/// Every edge of a wire as the source and the curve of a projected element
/// (a wire made in the same step, not in the build yet).
pub fn wire_elements(
    plane: &Plane,
    wire: &Body,
) -> Result<Vec<(Reference, SketchEntity)>, &'static str> {
    (0..wire.solid.edges.len())
        .map(|e| {
            let curve = edge_on_plane(plane, &wire.solid, e)?;
            Ok((Reference::Sub(wire.edge_name(e)), curve))
        })
        .collect()
}

/// Edge `e` of `solid`, which lies in `plane`, as a sketch curve on it.
pub(crate) fn edge_on_plane(
    plane: &Plane,
    solid: &Solid,
    e: usize,
) -> Result<SketchEntity, &'static str> {
    project(plane, edge_source(solid, e))
}

/// The signed distance of `p` from the plane.
fn height(plane: &Plane, p: DVec3) -> f64 {
    (p - plane.origin).dot(plane.normal())
}

/// Where the line `a b` meets the plane, as a parameter along it (0 at `a`,
/// 1 at `b`); `None` when it is parallel to the plane.
fn line_hit(plane: &Plane, a: DVec3, b: DVec3) -> Option<f64> {
    let (da, db) = (height(plane, a), height(plane, b));
    let len = a.distance(b).max(1.0);
    ((da - db).abs() > EPS * len).then(|| da / (da - db))
}

/// The line where two planes meet: a point on it and its unit direction.
fn planes_meet(sketch: &Plane, other: &Plane) -> Result<(DVec3, DVec3), &'static str> {
    let (n, m) = (sketch.normal(), other.normal());
    let dir = n.cross(m);
    if dir.length() <= 1e-9 {
        return Err("err_x3d_parallel");
    }
    let dir = dir.normalize();
    // A point of both planes (n.x = d1, m.x = d2, unit normals), then the
    // one nearest the sketch origin.
    let (d1, d2, c) = (n.dot(sketch.origin), m.dot(other.origin), n.dot(m));
    let det = 1.0 - c * c;
    let p = (n * (d1 - d2 * c) + m * (d2 - d1 * c)) / det;
    let p = p + dir * (sketch.origin - p).dot(dir);
    Ok((p, dir))
}

/// Where an edge crosses the plane: its points on the plane (both ends of
/// an edge lying in it).
fn crossings(plane: &Plane, solid: &Solid, e: usize) -> Result<Vec<DVec3>, &'static str> {
    let edge = &solid.edges[e];
    let mut out = Vec::new();
    match &edge.curve {
        Curve::Line(_) => {
            let (a, b) = (edge.eval(edge.t0), edge.eval(edge.t1));
            let (da, db) = (height(plane, a), height(plane, b));
            if da.abs() <= IN_PLANE && db.abs() <= IN_PLANE {
                out.extend([a, b]);
            } else if let Some(t) = line_hit(plane, a, b) {
                if (-EPS..=1.0 + EPS).contains(&t) {
                    out.push(a + (b - a) * t);
                }
            }
        }
        Curve::Circle(c) => {
            // h(t) = h0 + r (cos t x.n + sin t y.n) = 0.
            let n = plane.normal();
            let (h0, a, b) = (
                height(plane, c.center),
                c.radius * c.x.dot(n),
                c.radius * c.y.dot(n),
            );
            let r = (a * a + b * b).sqrt();
            if r <= EPS {
                if h0.abs() <= IN_PLANE {
                    out.extend([edge.eval(edge.t0), edge.eval(edge.t1)]);
                }
            } else if (h0 / r).abs() <= 1.0 {
                let phi = b.atan2(a);
                let k = (-h0 / r).clamp(-1.0, 1.0).acos();
                for t in [phi + k, phi - k] {
                    // Into the edge's range.
                    let mut t = t;
                    while t < edge.t0 - EPS {
                        t += TAU;
                    }
                    while t > edge.t0 + TAU + EPS {
                        t -= TAU;
                    }
                    if t <= edge.t1 + EPS {
                        out.push(edge.eval(t));
                    }
                }
            }
        }
        _ => return Err("err_x3d_curve"),
    }
    Ok(out)
}

/// A line of the sketch between the extreme points of `points` along `dir`.
fn line_through(plane: &Plane, points: &[DVec3]) -> Result<SketchEntity, &'static str> {
    let mut pts: Vec<DVec2> = Vec::new();
    for p in points {
        let q = plane.project(*p);
        if !pts.iter().any(|o| o.distance(q) <= 1e-7) {
            pts.push(q);
        }
    }
    match pts[..] {
        [] => Err("err_x3d_none"),
        [a, b] => Ok(SketchEntity::Line { a, b }),
        [_] => Err("err_x3d_touch"),
        _ => Err("err_x3d_complex"),
    }
}

fn intersect(plane: &Plane, src: Source) -> Result<Vec<SketchEntity>, &'static str> {
    let one = match src {
        Source::Segment(a, b, bounded) => {
            let t = line_hit(plane, a, b).ok_or("err_x3d_parallel")?;
            if bounded && !(-EPS..=1.0 + EPS).contains(&t) {
                return Err("err_x3d_none");
            }
            SketchEntity::Point {
                p: plane.project(a + (b - a) * t),
            }
        }
        Source::Plane(p) => {
            let (at, dir) = planes_meet(plane, &p)?;
            let (c, d) = (
                plane.project(at),
                plane.project(at + dir) - plane.project(at),
            );
            let d = d.normalize_or_zero() * PLANE_LINE_HALF;
            SketchEntity::Line { a: c - d, b: c + d }
        }
        // The simple faces in closed form; every other one, and one the
        // plane crosses more than once, by the kernel.
        Source::Face(body, f) => match intersect_face(plane, &body.solid, f) {
            Ok(curve) => curve,
            Err("err_x3d_complex" | "err_x3d_kind" | "err_x3d_curve") => {
                return cut::face(plane, &body.solid, f)
            }
            Err(e) => return Err(e),
        },
        Source::Arc { circle, t0, t1, .. } => {
            return cut::curve(plane, (Curve::Circle(circle), [t0, t1]))
        }
        Source::Free { curve, t0, t1, .. } => return cut::curve(plane, (curve, [t0, t1])),
        Source::Point(_) | Source::Spline { .. } | Source::OtherCurve => {
            return Err("err_x3d_kind")
        }
    };
    Ok(vec![one])
}

/// A planar face gives the line across it; a cylindrical face whose axis is
/// normal to the plane, its circle or arc there.
fn intersect_face(plane: &Plane, solid: &Solid, f: usize) -> Result<SketchEntity, &'static str> {
    let face = &solid.faces[f];
    let edges = || {
        face.loops
            .iter()
            .flatten()
            .map(|c| c.edge)
            .filter(|&e| !solid.edges[e].seam)
    };
    match face.surface {
        Surface::Plane(p) => {
            planes_meet(plane, &p)?;
            let mut points = Vec::new();
            for e in edges() {
                points.extend(crossings(plane, solid, e)?);
            }
            line_through(plane, &points)
        }
        Surface::Cylinder(c) => {
            let z = c.frame.z;
            if 1.0 - z.dot(plane.normal()).abs() > PARALLEL {
                return Err("err_x3d_kind");
            }
            // The plane must cut the face between its ends.
            let h = (plane.origin - c.frame.origin).dot(z);
            let heights: Vec<f64> = edges()
                .flat_map(|e| [solid.edges[e].start, solid.edges[e].end])
                .map(|v| (solid.vertices[v] - c.frame.origin).dot(z))
                .collect();
            let lo = heights.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if !(lo - IN_PLANE..=hi + IN_PLANE).contains(&h) {
                return Err("err_x3d_none");
            }
            // The angular extent is that of a circular edge of the face.
            let arc = edges().find_map(|e| {
                let edge = &solid.edges[e];
                match edge.curve {
                    Curve::Circle(circle) if (circle.radius - c.radius).abs() <= 1e-7 => {
                        Some((circle, edge.t0, edge.t1, edge.is_closed()))
                    }
                    _ => None,
                }
            });
            let (circle, t0, t1, closed) = arc.ok_or("err_x3d_kind")?;
            project_arc(plane, &circle, t0, t1, closed)
        }
        _ => Err("err_x3d_kind"),
    }
}

/// The curve a link of `kind` to `source` gives in a sketch on `plane`;
/// `last` is the linked element as it was (`None` for a new link). The first
/// one, where the source gives several ([`compute_all`]).
pub fn compute(
    doc: &Document,
    built: &Build,
    bodies: Bodies,
    plane: &Plane,
    kind: LinkKind,
    source_ref: &Reference,
    last: Option<&crate::sketch::Element>,
) -> Result<SketchEntity, &'static str> {
    compute_all(doc, built, bodies, plane, kind, source_ref, last)?
        .into_iter()
        .next()
        .ok_or("err_x3d_none")
}

/// Every curve a link of `kind` to `source` gives in a sketch on `plane`.
pub fn compute_all(
    doc: &Document,
    built: &Build,
    bodies: Bodies,
    plane: &Plane,
    kind: LinkKind,
    source_ref: &Reference,
    last: Option<&crate::sketch::Element>,
) -> Result<Vec<SketchEntity>, &'static str> {
    let near: Vec<DVec3> = last
        .map(|e| {
            e.points()
                .into_iter()
                .map(|(_, p)| plane.point(p, 0.0))
                .collect()
        })
        .unwrap_or_default();
    let src = source(doc, built, bodies, source_ref, &near)?;
    match kind {
        LinkKind::Projection => Ok(vec![project(plane, src)?]),
        LinkKind::Intersection => intersect(plane, src),
        LinkKind::Silhouette => match src {
            Source::Face(body, f) => silhouette::of_face(plane, &body.solid, f),
            _ => Err("err_s3d_face"),
        },
    }
}

/// What the update found for a sketch's links.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkUpdate {
    /// The sketch with the recomputed curves (and solved again), when one of
    /// them moved; `None` when nothing changed.
    pub sketch: Option<Arc<Sketch>>,
    /// The linked elements whose source is lost, with the reason: they keep
    /// their last position.
    pub broken: Vec<(ElementId, &'static str)>,
}

/// Are two curves of the same kind (a link keeps the kind it was made with)?
fn same_kind(a: &SketchEntity, b: &SketchEntity) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// May the linked element `id`, a circle or an arc, follow its source into the
/// other of the two? An edge is a whole circle or an arc as the faces around it
/// cut it: a boss's top circle is opened into an arc by a web that joins it and
/// is whole again when the web is deleted. Only when nothing in the sketch
/// holds the arc's ends (the hole's point at the centre, a dimension on the
/// radius, a point on the curve stay right on either) and no Fix holds its
/// unknowns (a circle has fewer).
#[doc(hidden)]
pub fn may_turn(sketch: &Sketch, id: ElementId, old: &SketchEntity, new: &SketchEntity) -> bool {
    use crate::sketch::{ConstraintKind, Part};
    let round =
        |c: &SketchEntity| matches!(c, SketchEntity::Circle { .. } | SketchEntity::Arc { .. });
    round(old)
        && round(new)
        && sketch.constraints.iter().all(|c| {
            let refs = c.kind.refs();
            let on_it = refs.iter().filter(|r| r.element() == Some(id));
            match c.kind {
                ConstraintKind::Fix { .. } => refs.iter().all(|r| r.element() != Some(id)),
                _ => on_it
                    .into_iter()
                    .all(|r| matches!(r.part, Part::Center | Part::Curve)),
            }
        })
}

/// A recomputed line keeps its ends where they were (start near the old
/// start), so constraints on them stay where the user put them.
fn keep_ends(old: &SketchEntity, new: SketchEntity) -> SketchEntity {
    match (old, new) {
        (SketchEntity::Line { a: a0, b: b0 }, SketchEntity::Line { a, b })
            if (*b0 - *a0).dot(b - a) < 0.0 =>
        {
            SketchEntity::Line { a: b, b: a }
        }
        (_, new) => new,
    }
}

/// Recomputes the linked elements of `sketch` lying on `plane`
/// (sketch-projection.md, "Update").
pub fn update(
    doc: &Document,
    built: &Build,
    bodies: Bodies,
    sketch: &Sketch,
    plane: &Plane,
) -> LinkUpdate {
    let mut out = sketch.clone();
    let mut changed = false;
    let mut broken = Vec::new();
    for (first, link) in sketch.links.iter().enumerate() {
        // The elements of one source go together: each takes the curve
        // nearest to where it was.
        let same = |l: &&crate::sketch::Link| l.kind == link.kind && l.source == link.source;
        if sketch.links[..first].iter().any(|l| same(&l)) {
            continue;
        }
        let group: Vec<&crate::sketch::Element> = sketch.links[first..]
            .iter()
            .filter(same)
            .filter_map(|l| sketch.element(l.element))
            .collect();
        let near = group.first().copied();
        let found = compute_all(doc, built, bodies, plane, link.kind, &link.source, near);
        let found = match found {
            Ok(found) => found,
            Err(key) => {
                broken.extend(group.iter().map(|e| (e.id, key)));
                continue;
            }
        };
        let old: Vec<&SketchEntity> = group.iter().map(|e| &e.curve).collect();
        let suits = |k: usize, new: &SketchEntity| {
            same_kind(old[k], new) || may_turn(sketch, group[k].id, old[k], new)
        };
        let taken = pieces::assign(&old, &found, &suits);
        for ((k, last), new) in group.iter().enumerate().zip(taken) {
            let Some(new) = new.map(|n| found[n].clone()) else {
                broken.push((last.id, "err_x3d_none"));
                continue;
            };
            if !suits(k, &new) {
                broken.push((last.id, "err_p3d_changed"));
                continue;
            }
            let new = keep_ends(old[k], new);
            if new != *old[k] {
                if let Some(e) = out.elements.iter_mut().find(|e| e.id == last.id) {
                    e.curve = new;
                }
                changed = true;
            }
        }
    }
    if changed {
        crate::constrain::solve(&mut out, &[]);
    }
    LinkUpdate {
        sketch: changed.then(|| Arc::new(out)),
        broken,
    }
}

/// The bodies as the update had them at sketch `sketch`'s place (for picks
/// and snapping while it is edited: only what exists before the sketch can
/// be projected).
pub fn at_sketch(built: &Build, sketch: FeatureId) -> impl Fn(FeatureId) -> Option<Arc<Body>> + '_ {
    let states = built
        .sketch_inputs
        .iter()
        .find(|s| s.0 == sketch)
        .map(|s| s.1.as_slice())
        .unwrap_or_default();
    move |f| {
        let home = built.home(f);
        states
            .iter()
            .find(|b| b.0 == home)
            .and_then(|b| b.1.clone())
    }
}

/// May sketch `sketch` link to `f`, which the update has not reached at the
/// sketch's place? Yes for a feature of a Geometrical Set: a set is outside
/// the bodies' ordered chain, and the link itself then updates it before the
/// sketch. Not when it is built on a body's feature that comes after the
/// sketch (the link would close a cycle).
fn outside_the_order(doc: &Document, sketch: FeatureId, f: FeatureId) -> bool {
    if doc.body_of(f).is_some() {
        return false;
    }
    let mut todo = vec![f];
    let mut seen = Vec::new();
    while let Some(x) = todo.pop() {
        for p in doc.parents(x) {
            if seen.contains(&p) {
                continue;
            }
            if doc.body_of(p).is_some() && !doc.precedes(p, sketch) {
                return false;
            }
            seen.push(p);
            todo.push(p);
        }
    }
    true
}

/// The curve a new link of `kind` to `source` gives in sketch `sketch`; the
/// first one, where the source gives several ([`make_all`]).
pub fn make(
    doc: &Document,
    built: &Build,
    sketch: FeatureId,
    kind: LinkKind,
    source_ref: &Reference,
) -> Result<SketchEntity, &'static str> {
    make_all(doc, built, sketch, kind, source_ref)?
        .into_iter()
        .next()
        .ok_or("err_x3d_none")
}

/// The curves new links of `kind` to `source` give in sketch `sketch`, as
/// the model is at the sketch's place. Refuses a source made after the
/// sketch, or one that depends on it.
pub fn make_all(
    doc: &Document,
    built: &Build,
    sketch: FeatureId,
    kind: LinkKind,
    source_ref: &Reference,
) -> Result<Vec<SketchEntity>, &'static str> {
    let after = doc.descendants(sketch);
    if source_ref
        .features()
        .iter()
        .any(|f| *f == sketch || after.contains(f))
    {
        return Err("err_p3d_after");
    }
    // Another sketch gives its elements only when it comes before.
    if let Reference::Element { sketch: other, .. } = source_ref {
        if !doc.precedes(*other, sketch) {
            return Err("err_p3d_after");
        }
    }
    let plane = build::sketch_plane(doc, built, sketch)?;
    let there = at_sketch(built, sketch);
    let last = crate::reference::final_body(built);
    let bodies = |f: FeatureId| {
        there(f).or_else(|| outside_the_order(doc, sketch, f).then(|| last(f)).flatten())
    };
    match compute_all(doc, built, &bodies, &plane, kind, source_ref, None) {
        Err("err_ref_missing" | "err_upstream") => Err("err_p3d_after"),
        r => r,
    }
}

/// The name of edge `e` of a body (the faces that meet there, sorted,
/// numbered among edges between the same faces).
fn edge_name(body: &Body, e: usize) -> SubName {
    body.edge_name(e)
}

fn vertex_name(body: &Body, v: usize) -> SubName {
    body.vertex_name(v)
}

/// The elements of sketch `id` a pick of the whole sketch stands for: what
/// is drawn of it outside the Sketcher.
pub fn sketch_elements(doc: &Document, id: FeatureId) -> Vec<Reference> {
    let elements = doc.sketch(id).map(|s| s.elements.as_slice());
    elements
        .unwrap_or_default()
        .iter()
        .filter(|e| e.role == crate::sketch::ElementRole::Standard)
        .map(|e| Reference::Element {
            sketch: id,
            element: e.id,
        })
        .collect()
}

/// The boundary edges of a face (what Project 3D Elements makes of a picked
/// face), by name, as the face is at sketch `sketch`'s place. Seams are
/// left out; so are edges whose name is not unique.
pub fn face_edges(built: &Build, sketch: FeatureId, face: &FaceName) -> Vec<Reference> {
    let bodies = at_sketch(built, sketch);
    let Some(body) = bodies(face.feature) else {
        return Vec::new();
    };
    let Ok(f) = body.resolve_face(face) else {
        return Vec::new();
    };
    let mut out: Vec<Reference> = Vec::new();
    for c in body.solid.faces[f].loops.iter().flatten() {
        if body.solid.edges[c.edge].seam {
            continue;
        }
        let name = edge_name(&body, c.edge);
        let r = Reference::Sub(name.clone());
        if body.resolve(&name) == Ok(SubRef::Edge(c.edge)) && !out.contains(&r) {
            out.push(r);
        }
    }
    out
}

/// The edges and corners of the solids that lie in a sketch's plane, for
/// SmartPick (sketch-projection.md, "Snapping"): gathered once per update.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnapCandidates {
    /// The sketch they were gathered for.
    pub sketch: Option<FeatureId>,
    /// Corners: where, and the vertex.
    pub corners: Vec<(DVec2, Reference)>,
    /// The middles of the straight edges and arcs, and the centres of the
    /// round edges.
    pub middles: Vec<DVec2>,
    /// Edges: their projection, and the edge.
    pub edges: Vec<(SketchEntity, Reference)>,
}

/// At most this many edges are offered for snapping (a very large part
/// stays responsive).
const MAX_SNAP_EDGES: usize = 4000;

/// Gathers the snap candidates of sketch `sketch`: every edge of the bodies
/// (as they are at the sketch's place) lying in its plane, which includes
/// the edges of its support face, and their corners.
pub fn snap_candidates(doc: &Document, built: &Build, sketch: FeatureId) -> SnapCandidates {
    let mut out = SnapCandidates {
        sketch: Some(sketch),
        ..Default::default()
    };
    let Ok(plane) = build::sketch_plane(doc, built, sketch) else {
        return out;
    };
    let Some(states) = built.sketch_inputs.iter().find(|s| s.0 == sketch) else {
        return out;
    };
    for body in states.1.iter().filter_map(|b| b.1.as_ref()) {
        let solid = &body.solid;
        for (e, edge) in solid.edges.iter().enumerate() {
            if edge.seam || out.edges.len() >= MAX_SNAP_EDGES {
                continue;
            }
            let ends = [solid.vertices[edge.start], solid.vertices[edge.end]];
            let mid = edge.eval(0.5 * (edge.t0 + edge.t1));
            if ends
                .iter()
                .chain([&mid])
                .any(|p| height(&plane, *p).abs() > IN_PLANE)
            {
                continue;
            }
            let Ok(curve) = project(&plane, edge_source(solid, e)) else {
                continue;
            };
            if matches!(curve, SketchEntity::Point { .. }) {
                continue;
            }
            let name = edge_name(body, e);
            if body.resolve(&name) != Ok(SubRef::Edge(e)) {
                continue;
            }
            let r = Reference::Sub(name);
            if out.edges.iter().any(|x| x.1 == r) {
                continue;
            }
            let mut middle = |p: DVec2| {
                if !out.middles.iter().any(|m| m.distance(p) <= IN_PLANE) {
                    out.middles.push(p);
                }
            };
            if let Some((centre, _)) = crate::geom2::circle_of(&curve) {
                middle(centre);
            }
            if matches!(curve, SketchEntity::Line { .. } | SketchEntity::Arc { .. }) {
                middle(plane.project(mid));
            }
            out.edges.push((curve, r));
            let closed = edge.is_closed();
            for v in [edge.start, edge.end] {
                if closed {
                    break;
                }
                let name = vertex_name(body, v);
                if body.resolve(&name) != Ok(SubRef::Vertex(v)) {
                    continue;
                }
                let r = Reference::Sub(name);
                if !out.corners.iter().any(|c| c.1 == r) {
                    out.corners.push((plane.project(solid.vertices[v]), r));
                }
            }
        }
    }
    out
}

/// Does the selected `item` suit the box of Project (`Project3d`) or
/// Intersect (`Intersect3d`) 3D Elements, by its kind? Whether it gives a
/// curve is told when it is picked (a refusal names the reason).
pub fn accepts(
    cx: &dyn crate::command::ModelCx,
    filter: crate::command::SelFilter,
    item: &crate::command::SelItem,
) -> bool {
    use crate::command::{SelFilter, SelItem};
    use crate::doc::FeatureKind;
    if cx.active_sketch().is_none() {
        return false;
    }
    let project = filter == SelFilter::Project3d;
    match item {
        SelItem::Feature(id) => match cx.doc().feature(*id).map(|f| &f.kind) {
            Some(FeatureKind::RefPoint(_)) => project && cx.build().resolved(*id).is_some(),
            Some(FeatureKind::RefLine(_)) => cx.build().resolved(*id).is_some(),
            Some(FeatureKind::RefPlane(_)) => !project && cx.build().resolved(*id).is_some(),
            Some(FeatureKind::Plane(_)) => !project,
            // A whole sketch stands for its elements.
            Some(FeatureKind::Sketch(_)) => cx.active_sketch() != Some(*id),
            _ => false,
        },
        SelItem::Sub { name, .. } => project || !matches!(name, SubName::Vertex(_)),
        SelItem::Element { sketch, .. } => cx.active_sketch() != Some(*sketch),
        _ => false,
    }
}

/// The point of `curve` nearest `p`.
pub fn nearest_on(curve: &SketchEntity, p: DVec2) -> DVec2 {
    match *curve {
        SketchEntity::Line { a, b } => {
            let d = b - a;
            let t = ((p - a).dot(d) / d.length_squared().max(EPS)).clamp(0.0, 1.0);
            a + d * t
        }
        SketchEntity::Circle { center, radius } => {
            center + (p - center).normalize_or(DVec2::X) * radius
        }
        SketchEntity::Arc { center, start, end } => {
            let r = start.distance(center);
            let q = center + (p - center).normalize_or(DVec2::X) * r;
            let sweep = kangal_kernel::profile::arc_sweep(center, start, end);
            if kangal_kernel::profile::arc_sweep(center, start, q) <= sweep {
                q
            } else if p.distance(start) <= p.distance(end) {
                start
            } else {
                end
            }
        }
        SketchEntity::Point { p: q } => q,
        SketchEntity::Spline { .. } | SketchEntity::Ellipse { .. } => {
            crate::geom2::nearest_point(curve, p)
        }
    }
}
