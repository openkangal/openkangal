// SPDX-License-Identifier: AGPL-3.0-or-later
//! Translation, Rotation and Symmetry of a body (docs/design/features.md §9).
//!
//! A transformation feature moves the whole solid of its body by a rigid
//! motion or a mirror built from its references (`doc::Reference`), resolved
//! at the feature's place in the update order: faces, edges and vertices in
//! the body as it is just before the feature, sketch lines and points in their
//! sketch's plane as the update resolved it. The kernel keeps every index
//! (`Solid::transformed`, docs/design/transform.md §2), so every face keeps
//! its name and later features and redefinitions find their faces again.

use crate::body::{Body, Failure};
use crate::build::{self, Build};
use crate::command::{ModelCx, Pick, SelFilter, SelItem};
use crate::doc::{
    Document, FeatureId, FeatureKind, Reference, Rotation, RotationMode, Symmetry, Translation,
    TranslationMode,
};
use crate::naming::{SubName, SubRef};
use crate::sketch::SketchEntity;
use glam::DVec3;
use kangal_kernel::brep::{Solid, Surface};
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Plane;
use kangal_kernel::transform::Transform;
use std::f64::consts::PI;

/// What a reference stands for in space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Geometry {
    /// A plane feature, or a planar face (normal out of the material).
    Plane(Plane),
    /// A straight edge (from its start to its end) or a sketch line.
    Line { origin: DVec3, dir: DVec3 },
    /// The axis of a cylindrical or conical face (its frame's z).
    Axis { origin: DVec3, dir: DVec3 },
    /// A vertex or a sketch point.
    Point(DVec3),
    /// A curved edge, a face that is neither planar nor of revolution about
    /// an axis, a sketch circle or arc: no use to a transformation.
    Other,
}

impl Geometry {
    /// The direction it gives a Translation.
    pub fn direction(&self) -> Option<DVec3> {
        match *self {
            Geometry::Plane(p) => Some(p.normal()),
            Geometry::Line { dir, .. } | Geometry::Axis { dir, .. } => Some(dir),
            _ => None,
        }
    }

    /// The axis it gives a Rotation.
    pub fn axis(&self) -> Option<(DVec3, DVec3)> {
        match *self {
            Geometry::Line { origin, dir } | Geometry::Axis { origin, dir } => Some((origin, dir)),
            _ => None,
        }
    }

    /// The transform it gives a Symmetry, and the i18n key of its type.
    pub fn symmetry(&self) -> Option<(Transform, &'static str)> {
        match *self {
            Geometry::Plane(p) => Some((Transform::mirror(&p), "sym_type_plane")),
            Geometry::Point(p) => Some((Transform::point_symmetry(p), "sym_type_point")),
            Geometry::Line { origin, dir } | Geometry::Axis { origin, dir } => {
                Transform::rotation(origin, dir, PI).map(|t| (t, "sym_type_line"))
            }
            Geometry::Other => None,
        }
    }

    /// The point it gives a Point to Point translation or a Three Points
    /// rotation.
    pub fn point(&self) -> Option<DVec3> {
        match *self {
            Geometry::Point(p) => Some(p),
            _ => None,
        }
    }

    /// What it gives a rotation by two elements about the axis through
    /// `origin` along `dir` (unit): the direction from the axis to a point,
    /// a line's direction, a plane's normal, each seen in the plane normal
    /// to the axis (measured;
    /// docs/design/features.md).
    pub fn about_axis(&self, origin: DVec3, dir: DVec3) -> Option<DVec3> {
        let v = match *self {
            Geometry::Point(p) => p - origin,
            Geometry::Line { dir: d, .. } | Geometry::Axis { dir: d, .. } => d,
            Geometry::Plane(p) => p.normal(),
            Geometry::Other => return None,
        };
        let v = v - dir * v.dot(dir);
        (v.length() > 1e-9).then_some(v)
    }

    /// Does it suit what a selection box of `filter` asks for?
    pub fn suits(&self, filter: SelFilter) -> bool {
        match filter {
            SelFilter::Direction => self.direction().is_some(),
            SelFilter::Axis => self.axis().is_some(),
            SelFilter::RefPoint => self.point().is_some(),
            SelFilter::RotationElement => !matches!(self, Geometry::Other),
            SelFilter::SymmetryElement => self.symmetry().is_some(),
            SelFilter::ScalingReference => matches!(self, Geometry::Point(_) | Geometry::Plane(_)),
            _ => false,
        }
    }
}

/// A face, edge or vertex of `solid` in space.
fn sub_geometry(solid: &Solid, sub: SubRef) -> Geometry {
    match sub {
        SubRef::Vertex(v) => Geometry::Point(solid.vertices[v]),
        SubRef::Edge(e) => {
            let e = &solid.edges[e];
            match &e.curve {
                Curve::Line(_) => {
                    let (a, b) = (e.eval(e.t0), e.eval(e.t1));
                    match (b - a).try_normalize() {
                        Some(dir) => Geometry::Line { origin: a, dir },
                        None => Geometry::Other,
                    }
                }
                _ => Geometry::Other,
            }
        }
        SubRef::Face(f) => match solid.faces[f].surface {
            Surface::Plane(_) => solid.faces[f]
                .plane()
                .map_or(Geometry::Other, Geometry::Plane),
            Surface::Cylinder(c) => Geometry::Axis {
                origin: c.frame.origin,
                dir: c.frame.z,
            },
            Surface::Cone(c) => Geometry::Axis {
                origin: c.frame.origin,
                dir: c.frame.z,
            },
            _ => Geometry::Other,
        },
    }
}

/// A sketch element in space, on the sketch's plane.
fn element_geometry(plane: &Plane, curve: &SketchEntity) -> Geometry {
    match *curve {
        SketchEntity::Line { a, b } => {
            let (a, b) = (plane.point(a, 0.0), plane.point(b, 0.0));
            match (b - a).try_normalize() {
                Some(dir) => Geometry::Line { origin: a, dir },
                None => Geometry::Other,
            }
        }
        SketchEntity::Point { p } => Geometry::Point(plane.point(p, 0.0)),
        _ => Geometry::Other,
    }
}

/// What `reference` stands for at the place of `feature` in the update
/// (`None`: a feature being created, after everything). Faces, edges and
/// vertices are looked up in `body`, the body just before the feature, and
/// then in the other body that holds them ([`build::locate`]).
pub fn resolve(
    doc: &Document,
    built: &Build,
    body: Option<&Body>,
    feature: Option<FeatureId>,
    reference: &Reference,
) -> Result<Geometry, &'static str> {
    if let Some(me) = feature {
        if reference
            .features()
            .iter()
            .any(|&f| doc.is_downstream(f, me))
        {
            return Err("err_ref_later");
        }
    }
    match reference {
        // An origin plane or a reference element (features.md §16).
        Reference::Plane(id) => {
            crate::reference::feature_geometry(doc, built, *id).map(|r| r.geometry())
        }
        Reference::Sub(name) => {
            let (body, sub) = build::locate(doc, built, body, feature, name)?;
            Ok(sub_geometry(&body.solid, sub))
        }
        Reference::Element { sketch, element } => {
            let plane = build::sketch_plane(doc, built, *sketch)?;
            let curve = doc
                .sketch(*sketch)
                .and_then(|s| s.element(*element))
                .ok_or("err_ref_missing")?
                .curve
                .clone();
            Ok(element_geometry(&plane, &curve))
        }
        Reference::Frame(frame) => {
            crate::reference::frame_geometry(doc, built, *frame).map(|g| g.geometry())
        }
    }
}

/// The transform of a Translation, Rotation or Symmetry, or the i18n key
/// of why it cannot be made.
pub fn transform_of(
    doc: &Document,
    built: &Build,
    body: Option<&Body>,
    feature: Option<FeatureId>,
    kind: &FeatureKind,
) -> Result<Transform, &'static str> {
    let geometry = |r: &Reference| resolve(doc, built, body, feature, r);
    match kind {
        FeatureKind::Translation(Translation {
            mode: TranslationMode::Coordinates,
            vector,
            ..
        }) => vector
            .is_finite()
            .then(|| Transform::translation(*vector))
            .ok_or("err_bad_value"),
        FeatureKind::Translation(Translation {
            mode: TranslationMode::PointToPoint,
            points,
            ..
        }) => {
            let [a, b] = points.as_slice() else {
                return Err("err_no_tr_points");
            };
            let point = |r| geometry(r)?.point().ok_or("err_ref_not_point");
            Ok(Transform::translation(point(b)? - point(a)?))
        }
        FeatureKind::Translation(t) => {
            let reference = t.direction.as_ref().ok_or("err_no_direction")?;
            let dir = geometry(reference)?
                .direction()
                .ok_or("err_ref_not_direction")?;
            t.distance
                .is_finite()
                .then(|| Transform::translation(dir * t.distance))
                .ok_or("err_bad_value")
        }
        FeatureKind::Rotation(r) => rotation_of(r, geometry),
        FeatureKind::AxisToAxis(a) => {
            let from = frame_of(doc, built, feature, &a.reference)?;
            let to = frame_of(doc, built, feature, &a.target)?;
            frame_to_frame(&from, &to).ok_or("err_bad_value")
        }
        FeatureKind::Symmetry(Symmetry { reference }) => geometry(reference)?
            .symmetry()
            .map(|(t, _)| t)
            .ok_or("err_ref_not_symmetry"),
        _ => Err("err_bool_input"),
    }
}

/// The transform of a rotation in any of its modes (measured).
fn rotation_of(
    r: &Rotation,
    geometry: impl Fn(&Reference) -> Result<Geometry, &'static str>,
) -> Result<Transform, &'static str> {
    if r.mode == RotationMode::ThreePoints {
        let [a, b, c] = r.elements.as_slice() else {
            return Err("err_no_rot_points");
        };
        let point = |x| geometry(x)?.point().ok_or("err_ref_not_point");
        let (a, b, c) = (point(a)?, point(b)?, point(c)?);
        // About the axis through the second point, normal to the plane of
        // the three, from the first towards the third: always less than a
        // half turn.
        let (u, w) = (a - b, c - b);
        let n = u.cross(w);
        if u.length() <= 1e-9 || w.length() <= 1e-9 || n.length() <= 1e-9 * u.length() * w.length()
        {
            return Err("err_rot_points_in_line");
        }
        let angle = n.length().atan2(u.dot(w));
        return Transform::rotation(b, n.normalize(), angle).ok_or("err_bad_value");
    }
    let axis = r.axis.as_ref().ok_or("err_no_rotation_axis")?;
    let (origin, dir) = geometry(axis)?.axis().ok_or("err_ref_not_axis")?;
    if r.mode == RotationMode::AxisAngle {
        return Transform::rotation(origin, dir, r.angle).ok_or("err_bad_value");
    }
    let [first, second] = r.elements.as_slice() else {
        return Err("err_no_rot_elements");
    };
    let dir = dir.try_normalize().ok_or("err_ref_not_axis")?;
    let seen = |x| {
        geometry(x)?
            .about_axis(origin, dir)
            .ok_or("err_rot_element_on_axis")
    };
    let (u, w) = (seen(first)?, seen(second)?);
    // The turn about the axis that takes the first to the second (the
    // axis's sense does not change the motion).
    let angle = u.cross(w).dot(dir).atan2(u.dot(w));
    Transform::rotation(origin, dir, angle).ok_or("err_bad_value")
}

/// An axis system in space: its origin and its X, Y, Z axes (unit,
/// right-handed).
pub type Frame = (DVec3, [DVec3; 3]);

/// The axis system `reference` stands for (Axis To Axis): an axis system
/// feature, or a part of one (its origin, an axis, a plane), or a part of
/// the part origin (the part's own axes); or the i18n key of why it is
/// none.
pub fn frame_of(
    doc: &Document,
    built: &Build,
    feature: Option<FeatureId>,
    reference: &Reference,
) -> Result<Frame, &'static str> {
    if let Some(me) = feature {
        if reference
            .features()
            .iter()
            .any(|&f| doc.is_downstream(f, me))
        {
            return Err("err_ref_later");
        }
    }
    let system = match reference {
        Reference::Plane(id) => Some(*id),
        Reference::Frame(f) => f.system,
        _ => return Err("err_ref_not_axis_system"),
    };
    let Some(id) = system else {
        return Ok((DVec3::ZERO, [DVec3::X, DVec3::Y, DVec3::Z]));
    };
    match crate::reference::feature_geometry(doc, built, id)? {
        crate::reference::Resolved::Frame { origin, x, y, z } => Ok((origin, [x, y, z])),
        _ => Err("err_ref_not_axis_system"),
    }
}

/// The rigid motion that takes the axis system `from` onto `to`.
pub fn frame_to_frame(from: &Frame, to: &Frame) -> Option<Transform> {
    let a = glam::DMat3::from_cols(from.1[0], from.1[1], from.1[2]);
    let b = glam::DMat3::from_cols(to.1[0], to.1[1], to.1[2]);
    let rot = b * a.transpose();
    Transform::from_parts(rot, to.0 - rot * from.0)
}

/// The axis system of an Affinity: its origin (the part origin when none
/// is given), its Z the normal of the XY plane (the part's Z when none),
/// its X the X axis seen in that plane (the part's X when none; the
/// plane's own x when the axis is normal to the plane).
pub fn affinity_frame(
    doc: &Document,
    built: &Build,
    body: Option<&Body>,
    feature: Option<FeatureId>,
    a: &crate::doc::Affinity,
) -> Result<Frame, &'static str> {
    let geometry = |r: &Reference| resolve(doc, built, body, feature, r);
    let origin = match &a.origin {
        Some(r) => geometry(r)?.point().ok_or("err_ref_not_point")?,
        None => DVec3::ZERO,
    };
    let plane = match &a.plane {
        Some(r) => match geometry(r)? {
            Geometry::Plane(p) => p,
            _ => return Err("err_ref_no_plane"),
        },
        None => Plane::XY,
    };
    let z = plane.normal().try_normalize().ok_or("err_bad_value")?;
    let given = match &a.axis {
        Some(r) => geometry(r)?.direction().ok_or("err_ref_not_direction")?,
        None => DVec3::X,
    };
    let seen = given - z * given.dot(z);
    let x = if seen.length() > 1e-9 * given.length().max(1.0) {
        seen.normalize()
    } else if a.axis.is_some() {
        return Err("err_affinity_axis_normal");
    } else {
        plane.x.try_normalize().ok_or("err_bad_value")?
    };
    Ok((origin, [x, z.cross(x), z]))
}

/// The kernel scalings of an Affinity, applied in order: a uniform one by
/// the ratio two or three axes share (none when none is shared or it is
/// 1), then one along each axis whose ratio still differs. A body whose
/// curved faces only one of the steps keeps analytic passes: a cylinder
/// along Z with equal X and Y ratios stays a cylinder.
pub fn affinity_steps(
    frame: &Frame,
    ratios: [f64; 3],
) -> Result<Vec<kangal_kernel::transform::Scaling>, &'static str> {
    use kangal_kernel::transform::Scaling;
    if !ratios.iter().all(|r| r.is_finite() && *r > 0.0) {
        return Err("err_affinity_ratio");
    }
    let same = |a: f64, b: f64| (a - b).abs() <= 1e-12 * a.max(b);
    let shared = if same(ratios[0], ratios[1]) || same(ratios[0], ratios[2]) {
        ratios[0]
    } else if same(ratios[1], ratios[2]) {
        ratios[1]
    } else {
        1.0
    };
    let mut steps = Vec::new();
    if !same(shared, 1.0) {
        steps.push(Scaling::uniform(frame.0, shared).ok_or("err_bad_value")?);
    }
    for (axis, ratio) in frame.1.iter().zip(ratios) {
        let k = ratio / shared;
        if !same(k, 1.0) {
            steps.push(Scaling::along(frame.0, *axis, k).ok_or("err_bad_value")?);
        }
    }
    Ok(steps)
}

/// The kernel scaling of a Scaling feature (transform.md §8): uniform about
/// a point, along the normal of a plane; or the i18n key of why there is
/// none.
pub fn scaling_of(
    doc: &Document,
    built: &Build,
    body: Option<&Body>,
    feature: Option<FeatureId>,
    s: &crate::doc::Scaling,
) -> Result<kangal_kernel::transform::Scaling, &'static str> {
    use kangal_kernel::transform::Scaling;
    if !(s.ratio.is_finite() && s.ratio > 0.0) {
        return Err("err_scaling_ratio");
    }
    match resolve(doc, built, body, feature, &s.reference)? {
        Geometry::Point(p) => Scaling::uniform(p, s.ratio),
        Geometry::Plane(plane) => Scaling::about_plane(&plane, s.ratio),
        _ => return Err("err_scaling_reference"),
    }
    .ok_or("err_bad_value")
}

/// `input` scaled: the same faces with the same names (the kernel keeps
/// every index, transform.md §8). A face the kernel cannot keep analytic
/// is named in the failure.
pub fn scale_body(
    doc: &Document,
    input: &Body,
    scaling: &kangal_kernel::transform::Scaling,
) -> Result<Body, Failure> {
    use kangal_kernel::transform::ScaleError;
    match input.solid.scaled(scaling) {
        Ok(solid) => Ok(Body {
            solid,
            faces: input.faces.clone(),
            merged: input.merged.clone(),
            lone: input.lone.clone(),
        }),
        Err(ScaleError::Surface { face, what }) => {
            let mut detail = input
                .faces
                .get(face)
                .map(|name| crate::body::face_words(doc, name))
                .unwrap_or_default();
            detail.0.push(crate::body::Word::Sep(": "));
            detail.0.push(crate::body::Word::Raw(what.to_owned()));
            Err(Failure {
                key: "err_scaling_surface",
                detail: Some(detail),
            })
        }
        Err(ScaleError::Curve { .. }) => Err("err_scaling_surface".into()),
        Err(ScaleError::OutsideModel) => Err("err_scaling_too_large".into()),
        Err(ScaleError::InvalidResult(_)) => Err("err_scaling_too_small".into()),
    }
}

/// `input` after the Affinity `a` (its faces keep their names), or the
/// failure of the first step that cannot keep a face analytic.
pub fn affine_body(
    doc: &Document,
    built: &Build,
    input: &Body,
    feature: Option<FeatureId>,
    a: &crate::doc::Affinity,
) -> Result<Body, Failure> {
    let frame = affinity_frame(doc, built, Some(input), feature, a)?;
    let mut body = input.clone();
    for step in affinity_steps(&frame, a.ratios)? {
        body = scale_body(doc, &body, &step).map_err(|f| match f.key {
            "err_scaling_surface" => Failure {
                key: "err_affinity_surface",
                detail: f.detail,
            },
            _ => f,
        })?;
    }
    Ok(body)
}

/// The body after the transformation `kind`: the same faces with the same
/// names, moved.
pub fn apply(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    let input = input.ok_or("err_transform_no_body")?;
    if let FeatureKind::Scaling(s) = kind {
        let scaling = scaling_of(doc, built, Some(input), Some(feature), s)?;
        return scale_body(doc, input, &scaling);
    }
    if let FeatureKind::Affinity(a) = kind {
        return affine_body(doc, built, input, Some(feature), a);
    }
    let t = transform_of(doc, built, Some(input), Some(feature), kind)?;
    Ok(Body {
        solid: input.solid.transformed(&t),
        faces: input.faces.clone(),
        merged: input.merged.clone(),
        lone: input.lone.clone(),
    })
}

/// The reference a selected item stands for.
pub fn reference_of(item: &SelItem) -> Option<Reference> {
    match item {
        SelItem::Feature(id) => Some(Reference::Plane(*id)),
        SelItem::Sub { name, .. } => Some(Reference::Sub(name.clone())),
        SelItem::Element { sketch, id } => Some(Reference::Element {
            sketch: *sketch,
            element: *id,
        }),
        SelItem::Frame(frame) => Some(Reference::Frame(*frame)),
        _ => None,
    }
}

/// The selected item a stored reference stands for (what a dialog's box
/// highlights).
pub fn item_of(reference: &Reference) -> Option<SelItem> {
    Some(match reference {
        Reference::Plane(id) => SelItem::Feature(*id),
        Reference::Sub(name) => SelItem::Sub {
            feature: reference.features().last().copied()?,
            name: name.clone(),
        },
        Reference::Element { sketch, element } => SelItem::Element {
            sketch: *sketch,
            id: *element,
        },
        Reference::Frame(frame) => SelItem::Frame(*frame),
    })
}

/// What a selected item stands for, as the model is shown now (the
/// selection filters of the transformation boxes ask it). Only the kind of
/// geometry matters here, and a rigid motion keeps it.
pub fn item_geometry(cx: &dyn ModelCx, item: &SelItem) -> Option<Geometry> {
    match item {
        SelItem::Feature(id) => crate::reference::feature_geometry(cx.doc(), cx.build(), *id)
            .ok()
            .map(|r| r.geometry()),
        SelItem::Sub { feature, name } => {
            let shape = cx.build().shape(*feature)?;
            Some(sub_geometry(&shape.solid, shape.resolve(name).ok()?))
        }
        SelItem::Element { sketch, id } if cx.active_sketch() != Some(*sketch) => {
            let plane = cx.sketch_plane(*sketch)?;
            let curve = cx.doc().sketch(*sketch)?.element(*id)?.curve.clone();
            Some(element_geometry(&plane, &curve))
        }
        SelItem::Frame(frame) => crate::reference::frame_geometry(cx.doc(), cx.build(), *frame)
            .ok()
            .map(|g| g.geometry()),
        _ => None,
    }
}

/// What a selection box shows for a stored reference.
pub fn pick_of(cx: &dyn ModelCx, reference: &Reference) -> Pick {
    match reference {
        Reference::Plane(id) => Pick::Feature(*id),
        Reference::Sub(SubName::Face(face)) => Pick::Face(*face),
        Reference::Sub(name) => {
            let owner = reference.features().last().copied().unwrap_or(FeatureId(0));
            match cx.build().shape(owner) {
                Some(shape) => match shape.resolve(name) {
                    Ok(sub) => Pick::Sub(shape.owner(name), sub),
                    Err(_) => Pick::Feature(shape.owner(name)),
                },
                None => Pick::Feature(owner),
            }
        }
        Reference::Element { sketch, element } => Pick::Element(*sketch, *element),
        Reference::Frame(frame) => Pick::Frame(*frame),
    }
}
