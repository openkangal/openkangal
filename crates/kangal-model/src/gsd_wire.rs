// SPDX-License-Identifier: AGPL-3.0-or-later
//! The second wireframe set of Surface Design
//! (docs/design/gsd-wireframe-2.md): geometry features whose result is a wire
//! or a point in a geometrical set, built on [`kangal_kernel::gsd_wire`].
//!
//! - **3D Curve Offset** ([`CurveOffset3D`]): a curve moved square to a
//!   pulling direction, keeping its height along it.
//! - **Combine** ([`Combine`]): the curve whose views along two
//!   directions are the two curves.
//! - **Reflect Line** ([`ReflectLine`]): where a surface's normal (or
//!   tangent plane) makes an angle with a direction.
//! - **Spine** ([`Spine`]): a curve square to a list of planar sections or
//!   planes.
//! - **Isoparametric Curve** ([`IsoCurve`]): a constant-parameter curve of
//!   a face through a point.
//! - **Spiral** ([`Spiral`]): a planar spiral about a centre.
//! - **Extremum** ([`Extremum`]) and **Extremum Polar**
//!   ([`ExtremumPolar`]): the point of an element furthest along up to
//!   three directions, or of a planar contour extreme in radius or angle.
//!
//! Names: every edge or point is `Extracted` 1, 2, ... of its feature, as
//! the first wireframe set names them.

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::wireframe::{self as wf, BodyOf};
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use kangal_kernel::gsd_wire::{self as gw, GsdWireError, Polar, SpiralSpec};
use kangal_kernel::wireframe::Piece;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

fn refs<'a>(
    rs: impl IntoIterator<Item = &'a Option<Reference>> + 'a,
) -> impl Iterator<Item = FeatureId> + 'a {
    rs.into_iter().flatten().flat_map(|r| r.features())
}

/// A 3D Curve Offset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CurveOffset3D {
    pub curve: Option<Reference>,
    /// The pulling direction (a line, an edge, a plane's normal).
    pub direction: Option<Reference>,
    /// mm; parameter `Offset`.
    pub distance: f64,
    /// The other side.
    #[serde(default)]
    pub reversed: bool,
}

impl Default for CurveOffset3D {
    fn default() -> Self {
        CurveOffset3D {
            curve: None,
            direction: None,
            distance: 5.0,
            reversed: false,
        }
    }
}

impl CurveOffset3D {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        refs([&self.curve, &self.direction])
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        [&mut self.curve, &mut self.direction].into_iter().flatten()
    }
}

/// A Combine: Normal mode when the directions are empty (each curve
/// along its own plane's normal), else Along directions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Combine {
    pub first: Option<Reference>,
    pub second: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_direction: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_direction: Option<Reference>,
}

impl Combine {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        refs([
            &self.first,
            &self.second,
            &self.first_direction,
            &self.second_direction,
        ])
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        [
            &mut self.first,
            &mut self.second,
            &mut self.first_direction,
            &mut self.second_direction,
        ]
        .into_iter()
        .flatten()
    }
}

/// A Reflect Line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReflectLine {
    /// A surface (a sheet or a solid's skin) or a face.
    pub support: Option<Reference>,
    pub direction: Option<Reference>,
    /// In place of a direction the way from the surface to this point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Reference>,
    /// Radians in `[0, π]`; parameter `Angle`.
    pub angle: f64,
    /// The angle is between the direction and the tangent plane (else
    /// the normal).
    #[serde(default)]
    pub tangent: bool,
}

impl Default for ReflectLine {
    fn default() -> Self {
        ReflectLine {
            support: None,
            direction: None,
            source: None,
            angle: 90f64.to_radians(),
            tangent: false,
        }
    }
}

impl ReflectLine {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        refs([&self.support, &self.direction, &self.source])
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        [&mut self.support, &mut self.direction, &mut self.source]
            .into_iter()
            .flatten()
    }
}

/// A Spine: through planar sections or square to planes, in order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spine {
    pub sections: Vec<Reference>,
}

impl Spine {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.sections.iter().flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.sections.iter_mut()
    }
}

/// An Isoparametric Curve.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct IsoCurve {
    /// A face (or a one-face surface).
    pub support: Option<Reference>,
    /// The point it runs through (its nearest point on the face).
    pub point: Option<Reference>,
    /// The other parameter direction (Swap).
    #[serde(default)]
    pub swapped: bool,
    /// Further points, a curve through each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<Reference>,
}

impl IsoCurve {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        refs([&self.support, &self.point]).chain(self.more.iter().flat_map(|r| r.features()))
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        [&mut self.support, &mut self.point]
            .into_iter()
            .flatten()
            .chain(&mut self.more)
    }
}

/// How a Spiral's extent is given (Type).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpiralMode {
    /// Revolutions and end angle, end radius.
    #[default]
    AngleRadius,
    /// Revolutions and end angle, pitch.
    AnglePitch,
    /// End radius and pitch.
    RadiusPitch,
}

impl SpiralMode {
    pub const ALL: [SpiralMode; 3] = [
        SpiralMode::AngleRadius,
        SpiralMode::AnglePitch,
        SpiralMode::RadiusPitch,
    ];
    pub const LABELS: &'static [&'static str] = &[
        "opt_spiral_angle_radius",
        "opt_spiral_angle_pitch",
        "opt_spiral_radius_pitch",
    ];
}

/// A Spiral.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spiral {
    /// The plane it lies in.
    pub support: Option<Reference>,
    /// The centre (projected onto the plane).
    pub center: Option<Reference>,
    /// Where angle 0 points (projected onto the plane); empty: the
    /// plane's first axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<Reference>,
    #[serde(default)]
    pub mode: SpiralMode,
    /// mm; parameter `StartRadius`.
    pub start_radius: f64,
    /// mm; parameter `EndRadius` (AngleRadius, RadiusPitch).
    pub end_radius: f64,
    /// Whole turns; parameter `Revolutions` (AngleRadius, AnglePitch).
    pub revolutions: f64,
    /// Radians past the turns; parameter `EndAngle`.
    pub end_angle: f64,
    /// mm gained per turn; parameter `Pitch` (AnglePitch, RadiusPitch).
    pub pitch: f64,
    #[serde(default)]
    pub clockwise: bool,
}

impl Default for Spiral {
    fn default() -> Self {
        Spiral {
            support: None,
            center: None,
            reference: None,
            mode: SpiralMode::AngleRadius,
            start_radius: 10.0,
            end_radius: 50.0,
            revolutions: 5.0,
            end_angle: 0.0,
            pitch: 8.0,
            clockwise: false,
        }
    }
}

impl Spiral {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        refs([&self.support, &self.center, &self.reference])
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        [&mut self.support, &mut self.center, &mut self.reference]
            .into_iter()
            .flatten()
    }

    /// The angle swept and the end radius.
    pub fn extent(&self) -> Result<(f64, f64), Failure> {
        let turned = self.revolutions * TAU + self.end_angle;
        let ok = |v: f64| v.is_finite();
        if !(ok(self.start_radius) && ok(self.end_radius) && ok(turned) && ok(self.pitch)) {
            return Err("err_spiral_value".into());
        }
        match self.mode {
            SpiralMode::AngleRadius => Ok((turned, self.end_radius)),
            SpiralMode::AnglePitch => Ok((turned, self.start_radius + self.pitch * turned / TAU)),
            SpiralMode::RadiusPitch => {
                if self.pitch == 0.0 {
                    return Err("err_spiral_value".into());
                }
                let turned = (self.end_radius - self.start_radius) / self.pitch * TAU;
                Ok((turned, self.end_radius))
            }
        }
    }
}

/// One direction of an Extremum.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExtremumDirection {
    pub direction: Option<Reference>,
    /// Furthest along it (else least far).
    pub max: bool,
}

/// An Extremum: the point of an element furthest (or least far) along a
/// direction; a second and a third direction settle ties.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Extremum {
    pub element: Option<Reference>,
    pub first: ExtremumDirection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<ExtremumDirection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub third: Option<ExtremumDirection>,
}

impl Default for Extremum {
    fn default() -> Self {
        Extremum {
            element: None,
            first: ExtremumDirection {
                direction: None,
                max: true,
            },
            second: None,
            third: None,
        }
    }
}

impl Extremum {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        std::iter::once(&self.element)
            .chain(std::iter::once(&self.first.direction))
            .chain(self.second.iter().map(|d| &d.direction))
            .chain(self.third.iter().map(|d| &d.direction))
            .flatten()
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        std::iter::once(&mut self.element)
            .chain(std::iter::once(&mut self.first.direction))
            .chain(self.second.iter_mut().map(|d| &mut d.direction))
            .chain(self.third.iter_mut().map(|d| &mut d.direction))
            .flatten()
    }
}

/// What an Extremum Polar looks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PolarKind {
    #[default]
    MaxRadius,
    MinRadius,
    MaxAngle,
    MinAngle,
}

impl PolarKind {
    pub const ALL: [PolarKind; 4] = [
        PolarKind::MaxRadius,
        PolarKind::MinRadius,
        PolarKind::MaxAngle,
        PolarKind::MinAngle,
    ];
    pub const LABELS: &'static [&'static str] = &[
        "opt_polar_max_radius",
        "opt_polar_min_radius",
        "opt_polar_max_angle",
        "opt_polar_min_angle",
    ];

    fn kernel(self) -> Polar {
        match self {
            PolarKind::MaxRadius => Polar::MaxRadius,
            PolarKind::MinRadius => Polar::MinRadius,
            PolarKind::MaxAngle => Polar::MaxAngle,
            PolarKind::MinAngle => Polar::MinAngle,
        }
    }
}

/// An Extremum Polar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExtremumPolar {
    pub kind: PolarKind,
    /// A planar curve.
    pub contour: Option<Reference>,
    /// The plane of the contour.
    pub support: Option<Reference>,
    /// The pole (projected onto the plane); empty: the plane's origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Reference>,
    /// Angle 0 (projected onto the plane); empty: the plane's first axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<Reference>,
}

impl ExtremumPolar {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        refs([&self.contour, &self.support, &self.origin, &self.reference])
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        [
            &mut self.contour,
            &mut self.support,
            &mut self.origin,
            &mut self.reference,
        ]
        .into_iter()
        .flatten()
    }
}

// Building

fn failed(e: GsdWireError) -> Failure {
    let key = match &e {
        GsdWireError::Empty => "err_gsd_missing",
        GsdWireError::NotChained => "err_gsd_surface_chain",
        GsdWireError::AlongPull => "err_curve_offset_along",
        GsdWireError::Fold => "err_curve_offset_fold",
        GsdWireError::ConcaveCorner { .. } => "err_curve_offset_corner",
        GsdWireError::Parallel => "err_combine_parallel",
        GsdWireError::NotPlanar => "err_gsd_not_planar",
        GsdWireError::NoResult => "err_gsd_no_result",
        GsdWireError::NotUnique => "err_extremum_not_unique",
        GsdWireError::BadValue(_) | GsdWireError::Wire(_) | GsdWireError::Fit(_) => {
            return Failure {
                key: "err_gsd_failed",
                detail: Some(Detail::raw(e.to_string())),
            }
        }
    };
    key.into()
}

/// The curves a reference stands for (no points, no surfaces).
fn curves_of(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Option<Reference>,
) -> Result<Vec<Piece>, Failure> {
    let r = r.as_ref().ok_or("err_gsd_missing")?;
    let geo = wf::gather_all(doc, built, body_of, [r])?;
    if geo.curves.is_empty() || !geo.points.is_empty() || geo.has_surfaces() {
        return Err("err_gsd_curve_input".into());
    }
    Ok(geo.curves)
}

fn direction(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    feature: FeatureId,
    r: &Option<Reference>,
) -> Result<DVec3, Failure> {
    let r = r.as_ref().ok_or("err_gsd_missing")?;
    crate::gsd_surface::direction(doc, built, body_of, feature, r)
        .map_err(|_| "err_gsd_direction".into())
}

/// The plane of `support` with its origin moved to `origin` (projected)
/// and its first axis turned to `reference` (projected), when given.
fn placed_plane(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    feature: FeatureId,
    support: &Option<Reference>,
    origin: &Option<Reference>,
    reference: &Option<Reference>,
) -> Result<Plane, Failure> {
    let s = support.as_ref().ok_or("err_gsd_missing")?;
    let mut plane = wf::plane(doc, built, body_of, s)?;
    let n = plane.normal().normalize();
    if let Some(o) = origin {
        let p = wf::point(doc, built, body_of, o)?;
        plane.origin = p - n * (p - plane.origin).dot(n);
    }
    if reference.is_some() {
        let d = direction(doc, built, body_of, feature, reference)?;
        let x = (d - n * d.dot(n))
            .try_normalize()
            .ok_or("err_gsd_reference_normal")?;
        plane.x = x;
        plane.y = n.cross(x);
    } else {
        plane.x = plane.x.normalize();
        plane.y = n.cross(plane.x);
    }
    Ok(plane)
}

/// The wire a 3D Curve Offset makes.
pub fn curve_offset(
    doc: &Document,
    built: &Build,
    def: &CurveOffset3D,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let pieces = curves_of(doc, built, body_of, &def.curve)?;
    let pull = direction(doc, built, body_of, feature, &def.direction)?;
    if !def.distance.is_finite() || def.distance.abs() <= kangal_kernel::tol::LINEAR {
        return Err("err_curve_offset_value".into());
    }
    let d = if def.reversed {
        -def.distance
    } else {
        def.distance
    };
    let made = gw::curve_offset_3d(&pieces, pull, d).map_err(failed)?;
    wf::wire_body(feature, &made)
}

/// The wire a Combine makes.
pub fn combine(
    doc: &Document,
    built: &Build,
    def: &Combine,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let a = curves_of(doc, built, body_of, &def.first)?;
    let b = curves_of(doc, built, body_of, &def.second)?;
    let along = |pieces: &[Piece], r: &Option<Reference>| -> Result<DVec3, Failure> {
        if r.is_some() {
            direction(doc, built, body_of, feature, r)
        } else {
            gw::plane_normal(pieces).ok_or_else(|| "err_combine_not_planar".into())
        }
    };
    let da = along(&a, &def.first_direction)?;
    let db = along(&b, &def.second_direction)?;
    let made = gw::combine(&a, da, &b, db).map_err(failed)?;
    wf::wire_body(feature, &made)
}

/// The faces a surface reference stands for.
fn faces_of(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Option<Reference>,
) -> Result<Vec<(std::sync::Arc<Body>, usize)>, Failure> {
    let r = r.as_ref().ok_or("err_gsd_missing")?;
    let geo = wf::gather_all(doc, built, body_of, [r])?;
    if geo.faces.is_empty() || !geo.curves.is_empty() || !geo.points.is_empty() {
        return Err("err_gsd_surface_input".into());
    }
    Ok(geo.faces)
}

/// The wire a Reflect Line makes.
pub fn reflect_line(
    doc: &Document,
    built: &Build,
    def: &ReflectLine,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let faces = faces_of(doc, built, body_of, &def.support)?;
    if !(def.angle.is_finite() && (0.0..=std::f64::consts::PI).contains(&def.angle)) {
        return Err("err_reflect_angle".into());
    }
    let level = if def.tangent {
        def.angle.sin()
    } else {
        def.angle.cos()
    };
    let on: Vec<(&Solid, usize)> = faces.iter().map(|(b, f)| (&b.solid, *f)).collect();
    let made = match &def.source {
        Some(r) => gw::reflect_lines_from(&on, wf::point(doc, built, body_of, r)?, level),
        None => {
            let dir = direction(doc, built, body_of, feature, &def.direction)?;
            gw::reflect_lines(&on, dir, level)
        }
    }
    .map_err(failed)?;
    wf::wire_body(feature, &made)
}

/// Where a spine crosses the plane through `origin` with the unit normal
/// `n`: at the station before, projected onto it (the origin for the first).
pub(crate) fn crossing(before: Option<&(DVec3, DVec3)>, origin: DVec3, n: DVec3) -> (DVec3, DVec3) {
    let from = before.map_or(origin, |s| s.0);
    (from - n * (from - origin).dot(n), n)
}

/// The wire a Spine makes.
pub fn spine(
    doc: &Document,
    built: &Build,
    def: &Spine,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    if def.sections.len() < 2 {
        return Err("err_spine_two".into());
    }
    let mut stations: Vec<(DVec3, DVec3)> = Vec::new();
    for r in &def.sections {
        let geo = wf::gather_all(doc, built, body_of, [r])?;
        let station = if !geo.curves.is_empty() && !geo.has_surfaces() && geo.points.is_empty() {
            let n = gw::plane_normal(&geo.curves).ok_or("err_spine_not_planar")?;
            // The middle of the section: the mean of points spread along it.
            let mut sum = DVec3::ZERO;
            let mut count = 0.0;
            for (c, [a, b]) in &geo.curves {
                for k in 0..16 {
                    sum += c.eval(a + (b - a) * (k as f64 + 0.5) / 16.0);
                    count += 1.0;
                }
            }
            (sum / count, n)
        } else {
            let plane = wf::plane(doc, built, body_of, r).map_err(|_| "err_spine_section")?;
            let n = plane.normal().normalize();
            crossing(stations.last(), plane.origin, n)
        };
        stations.push(station);
    }
    let made = gw::spine(&stations).map_err(failed)?;
    wf::wire_body(feature, &[made])
}

/// The wire an Isoparametric Curve makes.
pub fn iso_curve(
    doc: &Document,
    built: &Build,
    def: &IsoCurve,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let faces = faces_of(doc, built, body_of, &def.support)?;
    let first = def.point.as_ref().ok_or("err_gsd_missing")?;
    let mut made = Vec::new();
    for p in std::iter::once(first).chain(&def.more) {
        let at = wf::point(doc, built, body_of, p)?;
        // The face nearest the point.
        let (body, face) = faces
            .iter()
            .map(|(b, f)| {
                let s = &b.solid.faces[*f].surface;
                let d = s.eval(s.project(at)).distance(at);
                (b, *f, d)
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(b, f, _)| (b.clone(), f))
            .ok_or("err_gsd_missing")?;
        made.extend(gw::isoparametric(&body.solid, face, at, def.swapped).map_err(failed)?);
    }
    wf::wire_body(feature, &made)
}

/// The wire a Spiral makes.
pub fn spiral(
    doc: &Document,
    built: &Build,
    def: &Spiral,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    if def.center.is_none() {
        return Err("err_gsd_missing".into());
    }
    let plane = placed_plane(
        doc,
        built,
        body_of,
        feature,
        &def.support,
        &def.center,
        &def.reference,
    )?;
    let (sweep, end_radius) = def.extent()?;
    let spec = SpiralSpec {
        plane,
        start_radius: def.start_radius,
        end_radius,
        sweep,
        start_angle: 0.0,
        clockwise: def.clockwise,
    };
    let made = gw::spiral(&spec).map_err(|e| match e {
        GsdWireError::BadValue(_) => Failure::from("err_spiral_value"),
        e => failed(e),
    })?;
    wf::wire_body(feature, &[made])
}

/// The point an Extremum makes.
pub fn extremum(
    doc: &Document,
    built: &Build,
    def: &Extremum,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let r = def.element.as_ref().ok_or("err_gsd_missing")?;
    let geo = wf::gather_all(doc, built, body_of, [r])?;
    if !geo.planes.is_empty() {
        return Err("err_extremum_unbounded".into());
    }
    let mut dirs = vec![(
        direction(doc, built, body_of, feature, &def.first.direction)?,
        def.first.max,
    )];
    for d in [&def.second, &def.third].into_iter().flatten() {
        dirs.push((
            direction(doc, built, body_of, feature, &d.direction)?,
            d.max,
        ));
    }
    let el = gw::Elements {
        curves: geo.curves,
        faces: geo.faces.iter().map(|(b, f)| (&b.solid, *f)).collect(),
        points: geo.points,
    };
    let p = gw::extremum(&el, &dirs).map_err(failed)?;
    wf::point_body(feature, &[p])
}

/// The point an Extremum Polar makes.
pub fn extremum_polar(
    doc: &Document,
    built: &Build,
    def: &ExtremumPolar,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let curves = curves_of(doc, built, body_of, &def.contour)?;
    let plane = placed_plane(
        doc,
        built,
        body_of,
        feature,
        &def.support,
        &def.origin,
        &def.reference,
    )?;
    let p = gw::extremum_polar(&curves, &plane, def.kind.kernel()).map_err(failed)?;
    wf::point_body(feature, &[p])
}

/// The body a feature of this set makes; `err_gsd_missing` for any other
/// kind.
pub fn build(
    doc: &Document,
    built: &Build,
    kind: &crate::doc::FeatureKind,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    use crate::doc::FeatureKind as K;
    match kind {
        K::CurveOffset3D(x) => curve_offset(doc, built, x, feature, body_of),
        K::Combine(x) => combine(doc, built, x, feature, body_of),
        K::ReflectLine(x) => reflect_line(doc, built, x, feature, body_of),
        K::Spine(x) => spine(doc, built, x, feature, body_of),
        K::IsoCurve(x) => iso_curve(doc, built, x, feature, body_of),
        K::Spiral(x) => spiral(doc, built, x, feature, body_of),
        K::Extremum(x) => extremum(doc, built, x, feature, body_of),
        K::ExtremumPolar(x) => extremum_polar(doc, built, x, feature, body_of),
        _ => Err("err_gsd_missing".into()),
    }
}
