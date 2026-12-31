// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an Edge Fillet's options ask of the kernel: its values, the edges it
//! keeps and the elements it stops at, found on the body, for the fillet
//! itself and for the copies a pattern makes (docs/design/fillet-options.md
//! §2, §4, §5).

use super::{edge_at, edge_probe};
use crate::body::{face_words, Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{
    CornerKind, Document, EdgeFillet, FeatureId, FilletLimit, FilletSection, FilletSize, Reference,
};
use crate::naming::{Meet, SubName, SubRef};
use crate::transformation::Geometry;
use glam::DVec3;
use kangal_kernel::brep::{EdgeId, Face};
use kangal_kernel::fillet::{self as kf, LimitAt, SectionShape};
use kangal_kernel::leave_out::is_hollow;
use kangal_kernel::transform::Transform;

/// Whether the values can make any fillet; else the i18n key of why not.
pub fn check(fillet: &EdgeFillet) -> Result<(), &'static str> {
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let o = &fillet.options;
    match o.size {
        _ if fillet.variable.is_some() && !positive(fillet.radius) => {
            return Err("err_fillet_radius");
        }
        FilletSize::Radius if !positive(fillet.radius) => return Err("err_fillet_radius"),
        FilletSize::KeptEdges if o.keep.is_empty() => return Err("err_fillet_hold"),
        FilletSize::Width if !positive(o.width) => return Err("err_fillet_width"),
        _ => {}
    }
    if !o.own.iter().all(|x| positive(x.size)) {
        return Err("err_fillet_radius");
    }
    if !(o.hollow == 0.0 || positive(o.hollow)) {
        return Err("err_fillet_radius");
    }
    let c = &o.corners;
    if !(c.setback == 0.0 || positive(c.setback)) || !c.own.iter().all(|x| positive(x.length)) {
        return Err("err_fillet_setback");
    }
    let [least, most] = SectionShape::RANGE;
    let within = |v: f64| v >= least && v <= most;
    match o.section {
        FilletSection::Conic if !within(o.conic) => Err("err_fillet_shape"),
        FilletSection::Curvature if !within(o.tension) => Err("err_fillet_shape"),
        _ => Ok(()),
    }
}

/// The kernel's request for `fillet`.
pub(super) fn spec(
    fillet: &EdgeFillet,
    options: kf::FilletOptions,
    bounds: &Bounds,
) -> kf::FilletSpec {
    let o = &fillet.options;
    kf::FilletSpec {
        size: match o.size {
            FilletSize::Radius => kf::FilletSize::Radius(fillet.radius),
            FilletSize::Width => kf::FilletSize::Width(o.width),
            FilletSize::KeptEdges => kf::FilletSize::Hold,
        },
        law: bounds.law.clone(),
        shape: o.shape(),
        options,
        keep: bounds.keep.clone(),
        limits: bounds.limits.clone(),
        own_size: bounds.own_size.clone(),
        corners: kf::CornerSpec {
            blended: o.corners.kind != CornerKind::Automatic,
            curvature: o.corners.kind == CornerKind::Curvature,
            setback: (o.corners.setback > 0.0).then_some(o.corners.setback),
            own: bounds.setbacks.clone(),
        },
    }
}

/// The edges and the limits a fillet's options name, on a body.
#[derive(Clone, Debug, Default)]
pub(super) struct Bounds {
    pub keep: Vec<EdgeId>,
    pub limits: Vec<kf::FilletLimit>,
    pub own_size: Vec<(EdgeId, f64)>,
    pub setbacks: Vec<kf::Setback>,
    /// The radii of a variable fillet.
    pub law: Option<kf::VariableRadius>,
}

/// Gives the hollow ones of the chains of `edges` the radius the fillet has
/// for them; an edge with a size of its own keeps it.
pub(super) fn size_hollow(
    spec: &mut kf::FilletSpec,
    fillet: &EdgeFillet,
    body: &Body,
    edges: &[EdgeId],
) {
    let radius = fillet.options.hollow;
    let rounds = matches!(spec.size, kf::FilletSize::Radius(_)) && spec.law.is_none();
    if radius <= 0.0 || !rounds {
        return;
    }
    let hollow = |e: &EdgeId| is_hollow(&body.solid, *e);
    if spec.own_size.is_empty() && edges.iter().all(hollow) {
        spec.size = kf::FilletSize::Radius(radius);
        return;
    }
    // The last size given for a chain holds.
    let own = std::mem::take(&mut spec.own_size);
    let sized = edges.iter().copied().filter(hollow).map(|e| (e, radius));
    spec.own_size = sized.chain(own).collect();
}

/// Finds the kept edges and the limits of `fillet` on `body`. One that is
/// gone is a failure that names it: without it the fillet would be another
/// one.
pub(super) fn bounds(
    doc: &Document,
    built: &Build,
    fillet: &EdgeFillet,
    feature: FeatureId,
    body: &Body,
) -> Result<Bounds, Failure> {
    let mut out = Bounds::default();
    if let Some(v) = &fillet.variable {
        out.law = Some(super::variable_radii(doc, body, fillet.radius, v)?);
    }
    for name in &fillet.options.keep {
        let pieces = body.resolve_edge_pieces(name).map_err(|_| Failure {
            key: "err_fillet_keep_lost",
            detail: Some(meet_words(doc, name)),
        })?;
        out.keep.extend(pieces);
    }
    out.limits = limits(doc, built, &fillet.options.limits, feature, body)?;
    let lost = |name: &Meet| Failure {
        key: "err_fillet_own_lost",
        detail: Some(meet_words(doc, name)),
    };
    for own in &fillet.options.own {
        let pieces = body
            .resolve_edge_pieces(&own.edge)
            .map_err(|_| lost(&own.edge))?;
        out.own_size.extend(pieces.iter().map(|&e| (e, own.size)));
    }
    for own in &fillet.options.corners.own {
        let near = on_edge(body, &own.edge, own.at).ok_or_else(|| lost(&own.edge))?;
        let pieces = body
            .resolve_edge_pieces(&own.edge)
            .map_err(|_| lost(&own.edge))?;
        out.setbacks.extend(pieces.iter().map(|&edge| kf::Setback {
            edge,
            near,
            length: own.length,
        }));
    }
    Ok(out)
}

/// The elements a fillet or chamfer stops at, found on `body`.
pub(super) fn limits(
    doc: &Document,
    built: &Build,
    list: &[FilletLimit],
    feature: FeatureId,
    body: &Body,
) -> Result<Vec<kf::FilletLimit>, Failure> {
    list.iter()
        .map(|l| {
            Ok(kf::FilletLimit {
                at: limit(doc, built, l, feature, body)?,
                flip: l.other_side,
            })
        })
        .collect()
}

fn limit(
    doc: &Document,
    built: &Build,
    l: &FilletLimit,
    feature: FeatureId,
    body: &Body,
) -> Result<LimitAt, Failure> {
    let lost = || Failure {
        key: "err_fillet_limit_lost",
        detail: match &l.element {
            Reference::Sub(SubName::Face(f)) => Some(face_words(doc, f)),
            Reference::Sub(SubName::Edge(m) | SubName::Vertex(m)) => Some(meet_words(doc, m)),
            _ => None,
        },
    };
    match (&l.element, l.at) {
        (Reference::Sub(SubName::Edge(edge)), Some(at)) => {
            on_edge(body, edge, at).map(LimitAt::Point).ok_or_else(lost)
        }
        (Reference::Sub(name), _) => match body.resolve(name) {
            Ok(SubRef::Face(f)) => Ok(LimitAt::Face(body.solid.faces[f].clone())),
            Ok(SubRef::Vertex(v)) => Ok(LimitAt::Point(body.solid.vertices[v])),
            Ok(SubRef::Edge(_)) => Err("err_fillet_limit_kind".into()),
            // A plane of another body limits as it is.
            Err(_) => {
                let me = doc.feature(feature).map(|_| feature);
                match crate::transformation::resolve(doc, built, Some(body), me, &l.element) {
                    Ok(Geometry::Plane(p)) => Ok(LimitAt::Plane(p)),
                    Ok(Geometry::Point(p)) => Ok(LimitAt::Point(p)),
                    _ => Err(lost()),
                }
            }
        },
        (r, _) => {
            let me = doc.feature(feature).map(|_| feature);
            match crate::transformation::resolve(doc, built, Some(body), me, r) {
                Ok(Geometry::Plane(p)) => Ok(LimitAt::Plane(p)),
                Ok(Geometry::Point(p)) => Ok(LimitAt::Point(p)),
                Ok(_) => Err("err_fillet_limit_kind".into()),
                Err(_) => Err(lost()),
            }
        }
    }
}

/// The point of edge `name` nearest to `at`, on whichever of its pieces
/// lies nearest.
pub(super) fn on_edge(body: &Body, name: &Meet, at: DVec3) -> Option<DVec3> {
    let pieces = body.resolve_edge_pieces(name).ok()?;
    pieces
        .iter()
        .filter_map(|&e| body.solid.edges.get(e))
        .map(|c| c.eval(c.curve.project_in(at, c.t0.min(c.t1), c.t0.max(c.t1))))
        .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
}

/// An edge or vertex in words: the faces that meet there.
pub(super) fn meet_words(doc: &Document, name: &Meet) -> Detail {
    Detail::join(name.faces.iter().map(|f| face_words(doc, f)), ", ")
}

/// A point inside an edge and the edge's direction there.
type Place = (DVec3, DVec3);

/// The edges and limits of a fillet a pattern copies: where they are in the
/// original's body, to be found at a copy's place.
#[derive(Clone, Debug, Default)]
pub(super) struct Copied {
    keep: Vec<Place>,
    limits: Vec<kf::FilletLimit>,
    own_size: Vec<(Place, f64)>,
    setbacks: Vec<(Place, kf::Setback)>,
    law: Option<kf::VariableRadius>,
}

impl Copied {
    pub fn new(
        doc: &Document,
        built: &Build,
        fillet: &EdgeFillet,
        feature: FeatureId,
        input: Option<&Body>,
    ) -> Result<Copied, Failure> {
        let Some(body) = input else {
            return Ok(Copied::default());
        };
        let own = bounds(doc, built, fillet, feature, body)?;
        let place = |e: EdgeId| edge_probe(&body.solid, e);
        Ok(Copied {
            keep: own.keep.iter().map(|&e| place(e)).collect(),
            own_size: own.own_size.iter().map(|&(e, x)| (place(e), x)).collect(),
            setbacks: own.setbacks.iter().map(|&s| (place(s.edge), s)).collect(),
            limits: own.limits,
            law: own.law,
        })
    }

    /// The same moved by `t`, on `body`.
    pub fn moved(&self, t: &Transform, body: &Body) -> Result<Bounds, Failure> {
        let mut out = Bounds::default();
        let edge = |(p, along): Place| {
            edge_at(&body.solid, t.point(p), t.direction(along)).ok_or("err_pattern_dress_up_edge")
        };
        for &place in &self.keep {
            out.keep.push(edge(place)?);
        }
        for &(place, size) in &self.own_size {
            out.own_size.push((edge(place)?, size));
        }
        for &(place, setback) in &self.setbacks {
            out.setbacks.push(kf::Setback {
                edge: edge(place)?,
                near: t.point(setback.near),
                ..setback
            });
        }
        out.law = self.law.clone().map(|mut law| {
            for (p, _) in &mut law.points {
                *p = t.point(*p);
            }
            law
        });
        out.limits = moved_limits(&self.limits, t);
        Ok(out)
    }
}

/// `list` at the copy a pattern makes with the motion `t`.
pub(super) fn moved_limits(list: &[kf::FilletLimit], t: &Transform) -> Vec<kf::FilletLimit> {
    list.iter()
        .map(|l| {
            let mut flip = l.flip;
            let at = match &l.at {
                LimitAt::Plane(p) => {
                    // The image of the side, whichever way the moved plane's
                    // own normal looks.
                    let moved = p.transformed(t);
                    flip ^= moved.normal().dot(t.vector(p.normal())) < 0.0;
                    LimitAt::Plane(moved)
                }
                LimitAt::Face(f) => LimitAt::Face(Face {
                    surface: f.surface.transformed(t),
                    reversed: f.reversed,
                    loops: Vec::new(),
                }),
                LimitAt::Point(p) => LimitAt::Point(t.point(*p)),
            };
            kf::FilletLimit { at, flip }
        })
        .collect()
}
