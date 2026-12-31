// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Spline makes of its points beside a curve through them
//! (docs/design/surface-options.md §24): a curve held by them as control
//! points, the shortest way over a surface, a conic; and ends that go on from
//! a neighbouring curve.

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::gsd_curve::GsdSpline;
use crate::wireframe::{self as wf, BodyOf};
use glam::DVec3;
use kangal_kernel::bspline::{control_curve, follow_end, BsplineCurve};
use kangal_kernel::curve::{Curve, Line};
use kangal_kernel::gsd_surface::{conic_curve, SurfError};
use kangal_kernel::gsd_wire::shortest::shortest;
use kangal_kernel::gsd_wire::GsdWireError;
use kangal_kernel::surface::Surface;
use kangal_kernel::wireframe::{project_point, Piece};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// What the points of a Spline are to its curve.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplineWay {
    /// It runs through them.
    #[default]
    Through,
    /// They are its control points.
    Control,
    /// It joins them by the shortest way over the support.
    Shortest,
    /// Three: a conic from the first to the last, its end tangents meeting in
    /// the second. Five: the conic through them.
    Conic,
}

impl SplineWay {
    pub const ALL: [SplineWay; 4] = [
        SplineWay::Through,
        SplineWay::Control,
        SplineWay::Shortest,
        SplineWay::Conic,
    ];
    /// The dialog's list.
    pub const LABELS: &'static [&'static str] = &[
        "opt_spline_through",
        "opt_spline_control",
        "opt_spline_shortest",
        "opt_spline_conic",
    ];
}

/// What the reference at an end of a Spline is, and what the end takes of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplineEnd {
    /// It gives a direction.
    #[default]
    Direction,
    /// A curve that ends there: the spline goes on in its direction.
    Tangent,
    /// The same, with its bend.
    Bend,
}

impl SplineEnd {
    pub const ALL: [SplineEnd; 3] = [SplineEnd::Direction, SplineEnd::Tangent, SplineEnd::Bend];
    /// The dialog's list.
    pub const LABELS: &'static [&'static str] = &[
        "opt_spline_end_direction",
        "opt_spline_end_tangent",
        "opt_spline_end_bend",
    ];
}

/// The degree of a control curve, and the parameter of a conic, not given.
pub const DEGREE: u32 = 3;
pub const PARAMETER: f64 = 0.5;

/// A neighbour ends where the spline does, within this (mm).
const MEETS: f64 = 1e-3;
/// How far the shortest way may lie beside the faces of its support, mm.
const BESIDE: f64 = 1e-2;

fn failed(what: impl std::fmt::Display) -> Failure {
    Failure {
        key: "err_gsd_failed",
        detail: Some(Detail::raw(what.to_string())),
    }
}

/// What an end takes from its neighbour: the direction the spline runs there
/// and, if asked for, the curvature vector.
pub(crate) type Taken = Option<(DVec3, Option<DVec3>)>;

/// What the start and the end of an open spline from `first` to `last` take.
pub(crate) fn taken(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    def: &GsdSpline,
    [first, last]: [DVec3; 2],
) -> Result<[Taken; 2], Failure> {
    if def.closed && def.way == SplineWay::Through {
        return Ok([None; 2]);
    }
    let one =
        |how: SplineEnd, r: &Option<Reference>, at: DVec3, end: bool| -> Result<Taken, Failure> {
            let Some(r) = r.as_ref().filter(|_| how != SplineEnd::Direction) else {
                return Ok(None);
            };
            let mut geo = wf::Geo::default();
            wf::gather(doc, built, body_of, r, &mut geo)?;
            if geo.curves.is_empty() || !geo.points.is_empty() || geo.has_surfaces() {
                return Err(Failure::from("err_gsd_curve_input"));
            }
            let ends = (geo.curves.iter())
                .flat_map(|(c, range)| [(c, range[0], -1.0), (c, range[1], 1.0)]);
            let (c, t, out) = ends
                .min_by(|a, b| {
                    let far = |x: &(&Curve, f64, f64)| x.0.eval(x.1).distance(at);
                    far(a).total_cmp(&far(b))
                })
                .filter(|(c, t, _)| c.eval(*t).distance(at) <= MEETS)
                .ok_or("err_spline_apart")?;
            // Out of the neighbour into the spline; at its end the other way.
            let v = c.d1(t);
            let along = v.try_normalize().ok_or("err_spline_apart")?;
            let run = along * out * if end { -1.0 } else { 1.0 };
            let w = c.d2(t);
            let bend = (w - along * w.dot(along)) / v.length_squared();
            Ok(Some((run, (how == SplineEnd::Bend).then_some(bend))))
        };
    Ok([
        one(def.start_as, &def.start_tangent, first, false)?,
        one(def.end_as, &def.end_tangent, last, true)?,
    ])
}

/// `curve` with the ends its neighbours give; `within`: nothing between these
/// two shares of its run moves, nor past its first and last span.
pub(crate) fn followed(
    mut curve: BsplineCurve,
    ends: &[Taken; 2],
    within: Option<[f64; 2]>,
) -> Result<BsplineCurve, Failure> {
    let [a, b] = curve.domain();
    for (at_end, end) in [false, true].into_iter().zip(ends) {
        if let Some((along, bend)) = end {
            let place = within.map(|w| a + (b - a) * w[usize::from(at_end)]);
            curve = follow_end(&curve, at_end, *along, *bend, place).map_err(failed)?;
        }
    }
    Ok(curve)
}

/// The shares of the run at which a spline through `points` meets the second
/// and the last but one: it runs by the length of the chords.
pub(crate) fn inner_ends(points: &[DVec3]) -> [f64; 2] {
    let chords: Vec<f64> = points.windows(2).map(|w| w[0].distance(w[1])).collect();
    let total: f64 = chords.iter().sum();
    let last = chords.len() - 1;
    [chords[0] / total, 1.0 - chords[last] / total]
}

/// The wire of a spline that does not run through its points.
pub(crate) fn by_way(
    doc: &Document,
    built: &Build,
    def: &GsdSpline,
    points: &[DVec3],
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let wire = |curve: BsplineCurve| {
        let range = curve.domain();
        wf::wire_body(feature, &[(Curve::Bspline(Arc::new(curve)), range)])
    };
    match def.way {
        SplineWay::Through | SplineWay::Control => {
            let degree = def.degree.unwrap_or(DEGREE);
            if !(1..=7).contains(&degree) {
                return Err("err_spline_degree".into());
            }
            let ends = [points[0], points[points.len() - 1]];
            let curve = control_curve(points, degree as usize).map_err(failed)?;
            let given = taken(doc, built, body_of, def, ends)?;
            // With few points both ends would take the same ones.
            let within = (points.len() < 6).then_some([1.0, 0.0]);
            let curve = followed(curve, &given, within)?;
            match &def.support {
                Some(r) => {
                    let laid = crate::spline_shape::laid(doc, built, body_of, r, curve, &ends)?;
                    wf::wire_body(feature, &laid)
                }
                None => wire(curve),
            }
        }
        SplineWay::Shortest => {
            let r = def.support.as_ref().ok_or("err_gsd_missing")?;
            wf::wire_body(feature, &over(doc, built, body_of, r, points)?)
        }
        SplineWay::Conic => {
            if !matches!(points.len(), 3 | 5) {
                return Err("err_spline_conic_points".into());
            }
            let made = conic_curve(points, def.parameter.unwrap_or(PARAMETER));
            wire(made.map_err(|e| match e {
                SurfError::ConicSpec => "err_spline_conic_parameter".into(),
                SurfError::NotFlat => "err_spline_conic_plane".into(),
                SurfError::Collinear | SurfError::Degenerate | SurfError::NoShape { .. } => {
                    "err_spline_conic".into()
                }
                e => failed(e),
            })?)
        }
    }
}

/// The shortest ways from point to point over the one face or plane `r`.
fn over(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
    points: &[DVec3],
) -> Result<Vec<Piece>, Failure> {
    let mut on = wf::Geo::default();
    wf::gather(doc, built, body_of, r, &mut on)?;
    let surface = match (on.faces.as_slice(), on.planes.as_slice()) {
        ([], [plane]) => Surface::Plane(*plane),
        ([(body, f)], []) => body.solid.faces[*f].surface.clone(),
        _ => return Err("err_spline_one_face".into()),
    };
    let targets = on.targets();
    let mut run = Vec::new();
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let piece = if let Surface::Plane(p) = &surface {
            if [a, b]
                .iter()
                .any(|q| (*q - p.origin).dot(p.normal()).abs() > MEETS)
            {
                return Err("err_spline_support_points".into());
            }
            (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
        } else {
            let made = shortest(&surface, a, b).map_err(|e| match e {
                GsdWireError::BadValue(_) => "err_spline_support_points".into(),
                GsdWireError::NoResult => "err_spline_no_shortest".into(),
                e => failed(e),
            })?;
            made.0
        };
        // The way over the whole surface may leave the face.
        let (c, [t0, t1]) = &piece;
        for k in 0..=32 {
            let q = c.eval(t0 + (t1 - t0) * f64::from(k) / 32.0);
            let foot = project_point(q, &targets, None).map_err(failed)?;
            if foot.is_none_or(|f| f.distance(q) > BESIDE) {
                return Err("err_spline_leaves_support".into());
            }
        }
        run.push(piece);
    }
    Ok(run)
}
