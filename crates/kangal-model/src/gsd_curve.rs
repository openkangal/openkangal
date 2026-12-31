// SPDX-License-Identifier: AGPL-3.0-or-later
//! Helix and 3D Spline of Surface Design (surfaces S3,
//! docs/design/surfaces.md §2): free-form wires in a geometrical set, each
//! one B-spline edge (element 1) interpolated by the kernel.
//!
//! Helix is defined by a starting point, an axis
//! (a line), the pitch and height, the orientation (counterclockwise about
//! the axis direction, or clockwise), a starting angle and a taper angle
//! that makes the radius grow (outward) or shrink (inward) along the
//! height. Its type says which two of pitch, height and revolutions are
//! given (Pitch and Revolution, Height and Pitch, Height and
//! Revolution); with Height and Pitch the pitch may follow an S type
//! law from the pitch to an end pitch. Spline is defined by a Spline
//! Definition: points in order, an optional tangent direction at any point,
//! Close Spline. Parallel Curve offsets a curve on its support by a constant
//! distance or through a point ([`crate::parallel`]).

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::parallel::Support;
use crate::spline_shape::{self, PointShape};
use crate::spline_ways::{self, SplineEnd, SplineWay};
use crate::spring::{self, HelixPart};
use crate::wireframe::BodyOf;
use glam::DVec3;
use kangal_kernel::bspline::{BsplineCurve, Interpolation};
use kangal_kernel::curve::Curve;
use kangal_kernel::curve_offset::Corners;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

/// A Helix: a coil about an axis through a starting point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GsdHelix {
    /// The starting point; its distance from the axis is the radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Reference>,
    /// The axis: a line, a straight edge or an axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<Reference>,
    /// mm per turn; parameter `Pitch`.
    pub pitch: f64,
    /// mm along the axis; parameter `Height`.
    pub height: f64,
    /// Clockwise about the axis direction (Orientation).
    pub clockwise: bool,
    /// Radians the start is turned about the axis; parameter
    /// `StartingAngle`.
    pub start_angle: f64,
    /// Radians in `[0, π/2)`; parameter `TaperAngle`.
    pub taper: f64,
    /// The taper shrinks the radius (Way: Inward); else it grows.
    pub inward: bool,
    /// Which two of pitch, height and revolutions define the helix (absent:
    /// Height and Pitch).
    #[serde(default)]
    pub kind: HelixType,
    /// Turns (Pitch and Revolution, Height and Revolution); parameter
    /// `Revolutions`.
    #[serde(default = "ten")]
    pub revolutions: f64,
    /// The S type pitch law (Height and Pitch only): the pitch runs from
    /// `pitch` at the start to this at the end, smoothly (absent: constant
    /// pitch). Parameter `EndPitch`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_pitch: Option<f64>,
    /// `Parts`: what the coil is made of, from the start on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub coils: Vec<HelixPart>,
    /// `Parts`: a curve whose distance from the axis is the radius at every
    /// height; the taper is then unused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<Reference>,
}

fn ten() -> f64 {
    10.0
}

/// The two values a Helix is given by (the Helix types).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HelixType {
    /// Height and Pitch: the revolutions follow.
    #[default]
    HeightPitch,
    /// Pitch and Revolution: the height follows.
    PitchRevolutions,
    /// Height and Revolution: the pitch follows.
    HeightRevolutions,
    /// Several parts, each with its turns and its pitch.
    Parts,
}

impl HelixType {
    /// The choice list of the dialog, in this order.
    pub const OPTIONS: &'static [&'static str] = &[
        "opt_helix_height_pitch",
        "opt_helix_pitch_revolutions",
        "opt_helix_height_revolutions",
        "opt_helix_parts",
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> HelixType {
        match i {
            1 => HelixType::PitchRevolutions,
            2 => HelixType::HeightRevolutions,
            3 => HelixType::Parts,
            _ => HelixType::HeightPitch,
        }
    }
}

impl GsdHelix {
    /// The (start pitch, height) the type gives; `None` for a value that is
    /// not positive.
    pub fn pitch_and_height(&self) -> Option<(f64, f64)> {
        let ok = |v: f64| v.is_finite() && v > kangal_kernel::tol::LINEAR;
        let (p, h) = match self.kind {
            HelixType::HeightPitch => (self.pitch, self.height),
            HelixType::PitchRevolutions => (self.pitch, self.pitch * self.revolutions),
            HelixType::HeightRevolutions => (self.height / self.revolutions, self.height),
            HelixType::Parts => {
                let (turns, rise) = spring::whole(self);
                (rise / turns, rise)
            }
        };
        (ok(p) && ok(h) && ok(self.revolutions.max(1e-3))).then_some((p, h))
    }

    /// The pitch law: the end pitch when it applies.
    pub fn law_end(&self) -> Option<f64> {
        self.end_pitch
            .filter(|_| self.kind == HelixType::HeightPitch)
    }
}

impl Default for GsdHelix {
    /// The defaults: pitch 1 mm, height 10 mm, counterclockwise, no
    /// taper (unverified).
    fn default() -> GsdHelix {
        GsdHelix {
            start: None,
            axis: None,
            pitch: 1.0,
            height: 10.0,
            clockwise: false,
            start_angle: 0.0,
            taper: 0.0,
            inward: false,
            kind: HelixType::HeightPitch,
            revolutions: 10.0,
            end_pitch: None,
            coils: Vec::new(),
            profile: None,
        }
    }
}

impl GsdHelix {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.start
            .iter()
            .chain(self.axis.iter())
            .chain(self.profile.iter())
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        (self.start.iter_mut())
            .chain(self.axis.iter_mut())
            .chain(self.profile.iter_mut())
    }
}

/// A 3D Spline: a smooth curve through points in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct GsdSpline {
    /// The points, two or more (three for a closed spline).
    pub points: Vec<Reference>,
    /// The tangent direction at the first point (a line, an edge, a
    /// plane's normal).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_tangent: Option<Reference>,
    /// The tangent direction at the last point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_tangent: Option<Reference>,
    /// Close Spline: a periodic curve back to the first point (tangents
    /// are not used).
    pub closed: bool,
    /// Tangent directions at inner points: the spline is cut
    /// there into pieces interpolated each with its end tangents and
    /// joined, tangent through the point. The first and last point use
    /// `start_tangent` and `end_tangent`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tangents: Vec<PointTangent>,
    /// The surface or plane the curve lies on; the points must lie there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<Reference>,
    /// Tension and radius of curvature at points, by increasing point; not
    /// used on a closed spline.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shapes: Vec<PointShape>,
    /// What the points are to the curve. Other than `Through` it is open and
    /// `tangents` and `shapes` are not used.
    #[serde(default, skip_serializing_if = "crate::doc::is_default")]
    pub way: SplineWay,
    /// `Control`: the degree, 3 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub degree: Option<u32>,
    /// `Conic` of three points: 0.5 (when absent) a parabola, below an ellipse,
    /// above a hyperbola; parameter `Parameter`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter: Option<f64>,
    /// What `start_tangent` and `end_tangent` are: directions, or curves the
    /// spline goes on from.
    #[serde(default, skip_serializing_if = "crate::doc::is_default")]
    pub start_as: SplineEnd,
    #[serde(default, skip_serializing_if = "crate::doc::is_default")]
    pub end_as: SplineEnd,
}

/// A tangent direction at point `point` (index from 0) of a Spline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointTangent {
    pub point: usize,
    pub direction: Reference,
}

impl GsdSpline {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.points
            .iter()
            .chain(self.start_tangent.iter())
            .chain(self.end_tangent.iter())
            .chain(self.tangents.iter().map(|t| &t.direction))
            .chain(self.support.iter())
            .flat_map(|r| r.features())
    }

    /// The reference that gives the direction at point `i`, if any.
    pub fn tangent_at(&self, i: usize) -> Option<&Reference> {
        let direction = |how: SplineEnd| how == SplineEnd::Direction;
        if i == 0 {
            return (self.start_tangent.as_ref()).filter(|_| direction(self.start_as));
        }
        if i + 1 == self.points.len() {
            return (self.end_tangent.as_ref()).filter(|_| direction(self.end_as));
        }
        self.tangents
            .iter()
            .find(|t| t.point == i)
            .map(|t| &t.direction)
    }

    /// Sets (or with `None` clears) the tangent at point `i`.
    pub fn set_tangent(&mut self, i: usize, r: Option<Reference>) {
        if i == 0 {
            self.start_tangent = r;
        } else if i + 1 == self.points.len() {
            self.end_tangent = r;
        } else {
            self.tangents.retain(|t| t.point != i);
            if let Some(direction) = r {
                self.tangents.push(PointTangent {
                    point: i,
                    direction,
                });
                self.tangents.sort_by_key(|t| t.point);
            }
        }
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.points
            .iter_mut()
            .chain(self.start_tangent.iter_mut())
            .chain(self.end_tangent.iter_mut())
            .chain(self.tangents.iter_mut().map(|t| &mut t.direction))
            .chain(self.support.iter_mut())
    }
}

/// A Parallel Curve: a curve offset on its support.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GsdParallel {
    /// The curve: a wire result, an edge, a sketch or a sketch element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<Reference>,
    /// The support: a plane or the faces the curve lies on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<Reference>,
    /// mm; parameter `Offset`.
    pub distance: f64,
    /// The other side (Reverse Direction).
    pub reversed: bool,
    /// Parallel mode Geodesic (else Euclidean); on a planar
    /// support the two agree.
    pub geodesic: bool,
    /// Law: a Knowledge Law giving the offset over the curve's length;
    /// `distance` is then unused. Planar supports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub law: Option<Reference>,
    /// The curve on the other side too (Both Sides).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub both_sides: bool,
    /// Corners outside a turn stay sharp (Parallel corner type
    /// Sharp), else round.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sharp: bool,
    /// A point the curve passes; `distance` and `reversed` are then unused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through: Option<Reference>,
}

impl Default for GsdParallel {
    /// The default: Euclidean, 20 mm (unverified).
    fn default() -> GsdParallel {
        GsdParallel {
            curve: None,
            support: None,
            distance: 20.0,
            reversed: false,
            geodesic: false,
            law: None,
            both_sides: false,
            sharp: false,
            through: None,
        }
    }
}

impl GsdParallel {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.curve
            .iter()
            .chain(self.support.iter())
            .chain(self.law.iter())
            .chain(self.through.iter())
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.curve
            .iter_mut()
            .chain(self.support.iter_mut())
            .chain(self.law.iter_mut())
            .chain(self.through.iter_mut())
    }
}

fn kernel_failed(what: impl std::fmt::Display) -> Failure {
    Failure {
        key: "err_gsd_failed",
        detail: Some(Detail::raw(what.to_string())),
    }
}

/// The body a face or edge reference lies on (`None` for other kinds).
fn sub_body(r: &Reference, body_of: BodyOf) -> Option<std::sync::Arc<Body>> {
    match r {
        Reference::Sub(_) => r.features().last().and_then(|&f| body_of(f)),
        _ => None,
    }
}

/// The wire of one B-spline edge.
fn bspline_wire(feature: FeatureId, curve: BsplineCurve) -> Result<Body, Failure> {
    let range = curve.domain();
    crate::wireframe::wire_body(feature, &[(Curve::Bspline(Arc::new(curve)), range)])
}

/// Interpolation points per turn of a helix: the cubic through them stays
/// within about 1e-5 of the radius of the true coil.
const HELIX_POINTS_PER_TURN: f64 = 48.0;

pub fn helix(
    doc: &Document,
    built: &Build,
    def: &GsdHelix,
    feature: FeatureId,
    editing: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let (Some(start), Some(axis)) = (&def.start, &def.axis) else {
        return Err("err_gsd_missing".into());
    };
    let s = crate::wireframe::point(doc, built, body_of, start)?;
    let body = sub_body(axis, body_of);
    let (o, d) = crate::transformation::resolve(doc, built, body.as_deref(), editing, axis)?
        .axis()
        .ok_or("err_gsd_helix_axis")?;
    if def.kind == HelixType::Parts {
        let profile = match &def.profile {
            Some(r) => {
                let geo = crate::wireframe::gather_all(doc, built, body_of, [r])?;
                if geo.curves.is_empty() || !geo.points.is_empty() || geo.has_surfaces() {
                    return Err("err_gsd_curve_input".into());
                }
                Some(geo.curves)
            }
            None => None,
        };
        let made = spring::spring(def, s, [o, d], profile.as_deref())?;
        return bspline_wire(feature, made);
    }
    bspline_wire(feature, coil(def, s, o, d)?)
}

/// The curve of a helix from the point `s` about the axis through `o` along
/// `d`; the references of `def` are not read.
pub fn coil(def: &GsdHelix, s: DVec3, o: DVec3, d: DVec3) -> Result<BsplineCurve, Failure> {
    if def.kind == HelixType::Parts {
        return spring::spring(def, s, [o, d], None);
    }
    let d = d.try_normalize().ok_or("err_gsd_helix_axis")?;
    let (pitch, height) = def.pitch_and_height().ok_or(match def.kind {
        HelixType::HeightRevolutions => "err_gsd_helix_revolutions",
        _ if !(def.pitch > kangal_kernel::tol::LINEAR) => "err_gsd_helix_pitch",
        HelixType::PitchRevolutions => "err_gsd_helix_revolutions",
        HelixType::HeightPitch | HelixType::Parts => "err_gsd_helix_height",
    })?;
    let end_pitch = def.law_end();
    if end_pitch.is_some_and(|p| !p.is_finite() || p <= kangal_kernel::tol::LINEAR) {
        return Err("err_gsd_helix_pitch".into());
    }
    if !def.taper.is_finite() || def.taper < 0.0 || def.taper >= FRAC_PI_2 {
        return Err("err_gsd_helix_taper".into());
    }
    let rel = s - o;
    let along = rel.dot(d);
    let radial = rel - d * along;
    let r0 = radial.length();
    if r0 <= kangal_kernel::tol::LINEAR {
        return Err("err_gsd_helix_on_axis".into());
    }
    let grow = def.taper.tan() * if def.inward { -1.0 } else { 1.0 };
    if r0 + grow * height <= kangal_kernel::tol::LINEAR {
        return Err("err_gsd_helix_taper".into());
    }
    let e1 = radial / r0;
    let e2 = d.cross(e1) * if def.clockwise { -1.0 } else { 1.0 };
    // The pitch along the height: constant, or an S type law (a
    // smooth step from the start pitch to the end pitch, flat at both
    // ends); the turn angle is the integral of 2π / pitch.
    let pitch_at = |t: f64| -> f64 {
        match end_pitch {
            None => pitch,
            Some(p1) => {
                let x = (t / height).clamp(0.0, 1.0);
                pitch + (p1 - pitch) * x * x * (3.0 - 2.0 * x)
            }
        }
    };
    let angle = |t: f64| -> f64 {
        if end_pitch.is_none() {
            return def.start_angle + TAU * t / pitch;
        }
        // Simpson's rule on 64 panels of [0, t]: smooth integrand.
        let m = 64;
        let h = t / m as f64;
        let mut sum = 1.0 / pitch_at(0.0) + 1.0 / pitch_at(t);
        for i in 1..m {
            let w = if i % 2 == 1 { 4.0 } else { 2.0 };
            sum += w / pitch_at(h * i as f64);
        }
        def.start_angle + TAU * sum * h / 3.0
    };
    let at = |t: f64| -> DVec3 {
        let a = angle(t);
        o + d * (along + t) + (r0 + grow * t) * (a.cos() * e1 + a.sin() * e2)
    };
    let tangent = |t: f64| -> DVec3 {
        let a = angle(t);
        let w = TAU / pitch_at(t);
        let r = r0 + grow * t;
        d + grow * (a.cos() * e1 + a.sin() * e2) + r * w * (-a.sin() * e1 + a.cos() * e2)
    };
    let turns = height / pitch.min(end_pitch.unwrap_or(pitch));
    let n = ((turns * HELIX_POINTS_PER_TURN).ceil() as usize).clamp(8, 20_000);
    let points: Vec<DVec3> = (0..=n).map(|k| at(height * k as f64 / n as f64)).collect();
    let opts = Interpolation {
        start_tangent: Some(tangent(0.0)),
        end_tangent: Some(tangent(height)),
        ..Default::default()
    };
    BsplineCurve::interpolate(&points, &opts).map_err(kernel_failed)
}

pub fn spline(
    doc: &Document,
    built: &Build,
    def: &GsdSpline,
    feature: FeatureId,
    editing: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let needed = if def.closed && def.way == SplineWay::Through {
        3
    } else {
        2
    };
    let (points, first_of) = spline_points(doc, built, def, body_of)?;
    if points.len() < needed {
        return Err("err_gsd_spline_points".into());
    }
    if points
        .windows(2)
        .any(|w| w[0].distance(w[1]) <= kangal_kernel::tol::LINEAR)
    {
        return Err("err_gsd_spline_coincident".into());
    }
    if def.way != SplineWay::Through {
        return spline_ways::by_way(doc, built, def, &points, feature, body_of);
    }
    let ends = [points[0], points[points.len() - 1]];
    let ends = spline_ways::taken(doc, built, body_of, def, ends)?;
    let direction = |r: Option<&Reference>| -> Result<Option<DVec3>, Failure> {
        match r {
            None => Ok(None),
            Some(_) if def.closed => Ok(None),
            Some(r) => Ok(Some(
                crate::transformation::resolve(
                    doc,
                    built,
                    sub_body(r, body_of).as_deref(),
                    editing,
                    r,
                )?
                .direction()
                .ok_or("err_ref_not_direction")?,
            )),
        }
    };
    // A tangent belongs to a picked element: the first point it gives
    // (the last one for the spline's end).
    let place = |i: usize| match i + 1 == def.points.len() {
        true => points.len() - 1,
        false => first_of[i],
    };
    let mut tangents = vec![None; points.len()];
    for i in 0..def.points.len() {
        tangents[place(i)] = direction(def.tangent_at(i))?;
    }
    for (at, end) in [0, points.len() - 1].into_iter().zip(&ends) {
        if let Some((along, _)) = end {
            tangents[at] = Some(*along);
        }
    }
    let shapes: Vec<PointShape> = def
        .shapes
        .iter()
        .filter(|s| !def.closed && s.point < def.points.len())
        .map(|s| PointShape {
            point: place(s.point),
            ..s.clone()
        })
        .collect();
    let finish = |curve: BsplineCurve| {
        let curve = spline_shape::shaped(curve, &points, &shapes)?;
        // The points between are met whatever the neighbours ask for.
        let within = spline_ways::inner_ends(&points);
        let curve = spline_ways::followed(curve, &ends, Some(within))?;
        match &def.support {
            Some(r) => {
                let laid = spline_shape::laid(doc, built, body_of, r, curve, &points)?;
                crate::wireframe::wire_body(feature, &laid)
            }
            None => bspline_wire(feature, curve),
        }
    };
    // Cut at every inner point with a tangent: each piece is interpolated
    // with the tangents at its two ends, and the pieces are joined (the
    // joints are tangent, as the same direction is used on both sides).
    let mut cuts: Vec<usize> = vec![0];
    if !def.closed {
        cuts.extend((1..points.len() - 1).filter(|&i| tangents[i].is_some()));
    }
    cuts.push(points.len() - 1);
    if cuts.len() == 2 {
        let opts = Interpolation {
            start_tangent: tangents[0],
            end_tangent: tangents[points.len() - 1],
            closed: def.closed,
            ..Default::default()
        };
        return finish(BsplineCurve::interpolate(&points, &opts).map_err(kernel_failed)?);
    }
    let mut pieces = Vec::new();
    let mut breaks = vec![0.0];
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let opts = Interpolation {
            start_tangent: tangents[a],
            end_tangent: tangents[b],
            ..Default::default()
        };
        let piece = BsplineCurve::interpolate(&points[a..=b], &opts).map_err(kernel_failed)?;
        let chord: f64 = points[a..=b].windows(2).map(|p| p[0].distance(p[1])).sum();
        breaks.push(breaks.last().copied().unwrap_or(0.0) + chord);
        pieces.push(piece);
    }
    finish(kangal_kernel::bspline::join_chain(&pieces, &breaks, 1e-6).map_err(kernel_failed)?)
}

/// The points a Spline runs through, in order, and where the points of
/// each picked element start: an element of several points (a repetition)
/// gives them all.
pub fn spline_points(
    doc: &Document,
    built: &Build,
    def: &GsdSpline,
    body_of: BodyOf,
) -> Result<(Vec<DVec3>, Vec<usize>), Failure> {
    let mut points = Vec::new();
    let mut first_of = Vec::new();
    for r in &def.points {
        first_of.push(points.len());
        let mut geo = crate::wireframe::Geo::default();
        crate::wireframe::gather(doc, built, body_of, r, &mut geo)?;
        if geo.points.is_empty() || !geo.curves.is_empty() || geo.has_surfaces() {
            return Err("err_ref_not_point".into());
        }
        points.extend(geo.points);
    }
    Ok((points, first_of))
}

/// The wire a Parallel Curve makes: the curve's pieces, in order, offset in
/// the plane of the support.
pub fn parallel(
    doc: &Document,
    built: &Build,
    def: &GsdParallel,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let (Some(curve), Some(support)) = (&def.curve, &def.support) else {
        return Err("err_gsd_missing".into());
    };
    let mut geo = crate::wireframe::Geo::default();
    crate::wireframe::gather(doc, built, body_of, curve, &mut geo)?;
    if geo.curves.is_empty() || !geo.points.is_empty() || geo.has_surfaces() {
        return Err("err_gsd_parallel_curve".into());
    }
    // The pieces must follow each other (a wire's edges do; a sketch's
    // elements in the order drawn).
    let joined = geo.curves.windows(2).all(|w| {
        let (a, [_, e]) = &w[0];
        let (b, [s, _]) = &w[1];
        a.eval(*e).distance(b.eval(*s)) <= 1e-6 * (1.0 + a.eval(*e).length())
    });
    if !joined {
        return Err("err_gsd_parallel_chain".into());
    }
    if let Some(law) = &def.law {
        let law = law
            .features()
            .last()
            .and_then(|&f| doc.feature(f))
            .and_then(|f| match &f.kind {
                crate::doc::FeatureKind::Law(l) => Some(l),
                _ => None,
            })
            .ok_or("err_law_missing")?
            .follow(doc, built, body_of)?;
        let plane = crate::wireframe::plane(doc, built, body_of, support)
            .map_err(|_| Failure::from("err_gsd_parallel_support"))?;
        let chain = crate::law::Chain::new(geo.curves)?;
        let sign = if def.reversed { -1.0 } else { 1.0 };
        let side =
            |sign: f64| crate::law::law_parallel(&chain, plane.normal(), plane.origin, sign, &law);
        let mut pieces = side(sign)?;
        if def.both_sides {
            pieces.extend(side(-sign)?);
        }
        return crate::wireframe::wire_body(feature, &pieces);
    }
    let on = Support::of(doc, built, body_of, support)?;
    let corners = if def.sharp {
        Corners::Sharp
    } else {
        Corners::Round
    };
    let d = match &def.through {
        Some(r) => {
            let point = crate::wireframe::point(doc, built, body_of, r)?;
            on.distance_through(&geo.curves, point, def.geodesic, corners)
                .map_err(crate::parallel::failure)?
        }
        None if def.reversed => -def.distance,
        None => def.distance,
    };
    let side = |d: f64| {
        on.parallel(&geo.curves, d, def.geodesic, corners)
            .map_err(crate::parallel::failure)
    };
    let mut pieces = side(d)?;
    if def.both_sides {
        pieces.extend(side(-d)?);
    }
    crate::wireframe::wire_body(feature, &pieces)
}
