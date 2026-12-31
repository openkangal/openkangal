// SPDX-License-Identifier: AGPL-3.0-or-later
//! Freeform Shape core (SH1, docs/design/freeform-core.md §3): four history
//! features of free-form design, each a curve or surface result in a
//! geometrical set, built on the shape kernel ([`kangal_kernel::bspline`]).
//!
//! - **Rebuild** (`Rebuild.N`): a curve, a surface or a face refit to a
//!   control-point count and degree per direction, ends or boundary
//!   pinned. The deviation it reached is read back with the result.
//! - **Control Points** (`Control Points.N`): a list of edits of a curve's
//!   or an untrimmed surface's net, each keyed by its index, re-applied to
//!   the upstream net at every update. When the upstream counts no longer
//!   match the counts the edits were keyed to, the feature is stale: it
//!   passes its input through and says so (a warning, the result kept).
//! - **Match Curve** (`Match Curve.N`): a curve end made to meet a target
//!   curve with G0–G3, the other end kept on request.
//! - **Match Surface** (`Match Surface.N`): a surface boundary made to meet
//!   a target boundary with G0–G2, the opposite boundary kept on request.
//!   Both boundaries are whole iso-boundaries of untrimmed B-spline faces;
//!   anything else is refused with a hint. The continuity reached is
//!   measured after the match ([`edge_continuity`]) and read back as
//!   a connect checker shows it.
//!
//! A surface result is a sheet of one face (`Side.1`), a curve result a wire
//! of one edge.

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::naming::{FaceName, Role, SubRef};
use crate::sketch::ElementId;
use crate::wireframe::BodyOf;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::bspline::{
    curve_end_continuity, edge_continuity, match_curve_to, rebuild_curve, rebuild_surface,
    BsplineCurve, BsplineSurface, Continuity, CurveEnd, EdgeUv, EndPin, ShapeError, Side,
};
use kangal_kernel::curve::Curve;
use kangal_kernel::surface::Surface;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub use crate::freeform_edits::{
    ControlPoints, CpAxis, CpBox, CpEdit, CpHalf, CpLaw, CpMode, CpReach, MOST_HELD,
};
pub use crate::freeform_match_sides::MatchSide;
pub use crate::freeform_moved::{moved, Moved};
pub use crate::freeform_points::{apply_edits, control_points, halve, mirror, Mirror};
pub use crate::freeform_stages::{new_knot, staged, CpStage};

fn yes() -> bool {
    true
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_true(b: &bool) -> bool {
    *b
}

// ---------------------------------------------------------------------------
// Definitions
// ---------------------------------------------------------------------------

/// What a Rebuild pins at one end of a curve (end constraints).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FfPin {
    Free,
    /// The end point.
    #[default]
    Position,
    /// The end point and tangent.
    Tangent,
    /// The end point, tangent and curvature.
    Curvature,
}

impl FfPin {
    pub const ALL: [FfPin; 4] = [
        FfPin::Free,
        FfPin::Position,
        FfPin::Tangent,
        FfPin::Curvature,
    ];
    /// The dialog's list.
    pub const LABELS: &'static [&'static str] = &[
        "opt_ff_pin_free",
        "opt_ff_pin_position",
        "opt_ff_pin_tangent",
        "opt_ff_pin_curvature",
    ];

    fn kernel(self) -> EndPin {
        match self {
            FfPin::Free => EndPin::Free,
            FfPin::Position => EndPin::Position,
            FfPin::Tangent => EndPin::Tangent,
            FfPin::Curvature => EndPin::Curvature,
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(1)
    }
}

/// A continuity order of a match (Point, Tangent, Curvature; G3 beside
/// them).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FfOrder {
    G0,
    G1,
    #[default]
    G2,
    G3,
}

impl FfOrder {
    pub const ALL: [FfOrder; 4] = [FfOrder::G0, FfOrder::G1, FfOrder::G2, FfOrder::G3];
    /// The list of Match Curve and of Match Surface.
    pub const LABELS: &'static [&'static str] =
        &["opt_ff_g0", "opt_ff_g1", "opt_ff_g2", "opt_ff_g3"];

    pub fn order(self) -> usize {
        self as usize
    }
}

/// Which end of a curve a Match Curve moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FfEnd {
    Start,
    #[default]
    End,
}

impl FfEnd {
    pub const LABELS: &'static [&'static str] = &["opt_ff_end_start", "opt_ff_end_end"];

    fn kernel(self) -> CurveEnd {
        match self {
            FfEnd::Start => CurveEnd::Start,
            FfEnd::End => CurveEnd::End,
        }
    }
}

/// Rebuild: a curve, a surface or a face refit to a count and degree per
/// direction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rebuild {
    /// The curve, surface or face to rebuild.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<Reference>,
    /// Control points per direction (u, v); a curve uses the first.
    pub count: [u32; 2],
    /// Degree per direction; a curve uses the first.
    pub degree: [u32; 2],
    /// A curve's start and end pins.
    #[serde(default)]
    pub pins: [FfPin; 2],
    /// A surface's corners held and boundaries fitted to the input's.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub pin_boundary: bool,
    /// The counts grow until the result lies within this of the input, mm;
    /// `None`: they are taken as given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<f64>,
    /// A trimmed face is refitted inside its outline only, which has to have
    /// four corners; else its whole surface is.
    #[serde(default, skip_serializing_if = "is_false")]
    pub used_part: bool,
}

impl Default for Rebuild {
    fn default() -> Self {
        Rebuild {
            element: None,
            count: [6, 6],
            degree: [3, 3],
            pins: [FfPin::Position; 2],
            pin_boundary: true,
            within: None,
            used_part: false,
        }
    }
}

impl Rebuild {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.element.iter().flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.element.iter_mut()
    }
}

/// Match Curve.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatchCurve {
    /// The curve to change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<Reference>,
    #[serde(default)]
    pub end: FfEnd,
    /// The curve to meet (at its end nearer the moved end).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Reference>,
    #[serde(default)]
    pub order: FfOrder,
    /// The other end keeps its position and derivatives.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub keep_other: bool,
    /// A place on the target to meet it at instead of its end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Reference>,
    /// At `at`: run on the other way along the target.
    #[serde(default, skip_serializing_if = "is_false")]
    pub other_way: bool,
}

impl Default for MatchCurve {
    fn default() -> Self {
        MatchCurve {
            curve: None,
            end: FfEnd::End,
            target: None,
            order: FfOrder::G2,
            keep_other: true,
            at: None,
            other_way: false,
        }
    }
}

impl MatchCurve {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.curve
            .iter()
            .chain(self.target.iter())
            .chain(&self.at)
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        (self.curve.iter_mut())
            .chain(self.target.iter_mut())
            .chain(&mut self.at)
    }
}

/// Match Surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatchSurface {
    /// The boundary edge of the surface to change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<Reference>,
    /// The boundary edge of the surface to meet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Reference>,
    #[serde(default)]
    pub order: FfOrder,
    /// The opposite boundary keeps its place and cross derivatives.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub keep_opposite: bool,
    /// Project ends: the edge's corners are projected onto the target's
    /// boundary and the edge meets only the stretch between them, not the whole
    /// target edge.
    #[serde(default, skip_serializing_if = "is_false")]
    pub project_ends: bool,
    /// Another boundary of the same surface and what it meets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge2: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target2: Option<Reference>,
    /// The order of the second side; `None`: as the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order2: Option<FfOrder>,
    /// The sides after the second.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<MatchSide>,
    /// Rows of control points that may move at a side; `None`: all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<u32>,
    /// How far the surface runs on the way of its target, times as by itself,
    /// 0.3 to 3; parameter `Tension`.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub tension: f64,
    /// Both surfaces change and meet half the way; one side only.
    #[serde(default, skip_serializing_if = "is_false")]
    pub both: bool,
}

fn one() -> f64 {
    1.0
}

fn is_one(x: &f64) -> bool {
    *x == 1.0
}

impl Default for MatchSurface {
    fn default() -> Self {
        MatchSurface {
            edge: None,
            target: None,
            order: FfOrder::G2,
            keep_opposite: true,
            project_ends: false,
            edge2: None,
            target2: None,
            order2: None,
            more: Vec::new(),
            depth: None,
            tension: 1.0,
            both: false,
        }
    }
}

impl MatchSurface {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        [&self.edge, &self.target, &self.edge2, &self.target2]
            .into_iter()
            .flatten()
            .chain(
                self.more
                    .iter()
                    .flat_map(|m| m.edge.iter().chain(&m.target)),
            )
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        [
            &mut self.edge,
            &mut self.target,
            &mut self.edge2,
            &mut self.target2,
        ]
        .into_iter()
        .flatten()
        .chain((self.more.iter_mut()).flat_map(|m| m.edge.iter_mut().chain(&mut m.target)))
    }
}

// ---------------------------------------------------------------------------
// Results
// ---------------------------------------------------------------------------

/// What an update measured on a freeform result (kept in the build, not in
/// the file): a Rebuild's deviation, a match's continuity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    /// The largest distance of a Rebuild from its input, mm.
    pub deviation: Option<f64>,
    /// The control points per direction of a Rebuild that chose them.
    pub count: Option<[u32; 2]>,
    /// The continuity a match reached at its junction.
    pub continuity: Option<Continuity>,
    /// The order the match asked for.
    pub order: Option<FfOrder>,
}

/// The connect checker's limits: G0 0.001 mm, G1 0.5°, G2 5 %. The rate of
/// the bend (G3) has the last one too.
pub const GAP_TOLERANCE: f64 = 0.001;
pub const ANGLE_TOLERANCE: f64 = 0.5 * std::f64::consts::PI / 180.0;
pub const CURVATURE_TOLERANCE: f64 = 0.05;

impl Reading {
    /// Is the continuity reached within the connect checker's limits for
    /// the order asked?
    pub fn within(&self) -> Option<bool> {
        let c = self.continuity?;
        let order = self.order?.order();
        Some(
            c.gap.value <= GAP_TOLERANCE
                && (order < 1 || c.angle.value <= ANGLE_TOLERANCE)
                && (order < 2 || c.curvature.value <= CURVATURE_TOLERANCE)
                && (order < 3 || c.rate.is_none_or(|r| r.value <= CURVATURE_TOLERANCE)),
        )
    }
}

/// A freeform result: the body, a warning the result is kept with, and
/// what the update measured.
#[derive(Clone, Debug)]
pub struct Made {
    pub body: Body,
    pub note: Option<Failure>,
    pub reading: Reading,
}

/// A curve or surface input, as B-splines.
#[derive(Clone, Debug)]
pub enum Input {
    Curve(BsplineCurve),
    /// The surface and whether its face is untrimmed (bounded by its four
    /// iso-boundaries).
    Surface(BsplineSurface, bool),
}

impl Input {
    /// The control net counts (a curve's second is 1).
    pub fn net(&self) -> [u32; 2] {
        match self {
            Input::Curve(c) => [c.points().len() as u32, 1],
            Input::Surface(s, _) => [s.count()[0] as u32, s.count()[1] as u32],
        }
    }

    pub fn is_surface(&self) -> bool {
        matches!(self, Input::Surface(..))
    }

    /// The control points and the mesh lines between them (for the pole
    /// overlay of the Control Points dialog).
    pub fn net_lines(&self) -> (Vec<DVec3>, Vec<[DVec3; 2]>) {
        match self {
            Input::Curve(c) => {
                let p = c.points().to_vec();
                let lines = p.windows(2).map(|w| [w[0], w[1]]).collect();
                (p, lines)
            }
            Input::Surface(s, _) => {
                let [n, m] = s.count();
                let mut lines = Vec::new();
                for i in 0..n {
                    for j in 0..m {
                        if i + 1 < n {
                            lines.push([s.point(i, j), s.point(i + 1, j)]);
                        }
                        if j + 1 < m {
                            lines.push([s.point(i, j), s.point(i, j + 1)]);
                        }
                    }
                }
                (s.points().to_vec(), lines)
            }
        }
    }
}

pub(crate) fn shape_failure(e: ShapeError) -> Failure {
    let key = match &e {
        ShapeError::BadCount { .. } => "err_ff_count",
        ShapeError::BadDegree { .. } => "err_ff_degree",
        ShapeError::BadOrder { .. } => "err_ff_order",
        ShapeError::Rational => "err_ff_rational",
        ShapeError::Periodic => "err_ff_periodic",
        ShapeError::Degenerate | ShapeError::DegenerateTarget => "err_ff_degenerate",
        ShapeError::UndefinedNormal { .. } => "err_ff_no_normal",
        _ => "err_ff_failed",
    };
    Failure {
        key,
        detail: Some(Detail::raw(e.to_string())),
    }
}

/// The sheet of one surface, its face `Side.1` of `feature`.
pub(crate) fn sheet(feature: FeatureId, s: BsplineSurface) -> Result<Body, Failure> {
    let solid =
        kangal_kernel::gsd_surface::grid_sheet(&[vec![s]], false, false).map_err(|e| Failure {
            key: "err_ff_failed",
            detail: Some(Detail::raw(e.to_string())),
        })?;
    let names = (0..solid.faces.len())
        .map(|i| FaceName {
            feature,
            role: Role::Side,
            element: ElementId(i as u32 + 1),
            piece: 0,
            instance: None,
            seen: None,
        })
        .collect();
    Ok(Body::new(solid, names))
}

/// The wire of one curve.
fn wire(feature: FeatureId, c: BsplineCurve) -> Result<Body, Failure> {
    let range = c.domain();
    crate::wireframe::wire_body(feature, &[(Curve::Bspline(Arc::new(c)), range)])
}

pub(crate) fn body_of_input(feature: FeatureId, input: Input) -> Result<Body, Failure> {
    match input {
        Input::Curve(c) => wire(feature, c),
        Input::Surface(s, _) => sheet(feature, s),
    }
}

/// A tolerance for comparisons on `s`: a small share of its size.
fn size_tol(s: &BsplineSurface) -> f64 {
    let (lo, hi) = s.bbox();
    (lo.distance(hi) * 1e-6).max(1e-7)
}

/// Is face `f` of `solid` (on B-spline `s`) bounded by the whole of its
/// surface: one loop on the domain's boundary through its four corners?
pub fn untrimmed(solid: &Solid, f: usize, s: &BsplineSurface) -> bool {
    let face = &solid.faces[f];
    if face.loops.len() != 1 || s.periodic().iter().any(|p| *p) {
        return false;
    }
    let tol = size_tol(s).max(1e-6) * 10.0;
    let [[u0, u1], [v0, v1]] = s.domain();
    let corners = [
        s.eval(DVec2::new(u0, v0)),
        s.eval(DVec2::new(u1, v0)),
        s.eval(DVec2::new(u1, v1)),
        s.eval(DVec2::new(u0, v1)),
    ];
    let ends: Vec<DVec3> = face.loops[0]
        .iter()
        .flat_map(|ce| {
            let e = &solid.edges[ce.edge];
            [e.eval(e.t0), e.eval(e.t1)]
        })
        .collect();
    if !corners
        .iter()
        .all(|c| ends.iter().any(|p| p.distance(*c) <= tol))
    {
        return false;
    }
    face.loops[0]
        .iter()
        .all(|ce| edge_side(solid, ce.edge, s, false).is_some())
}

/// The iso-boundary of `s` edge `e` of `solid` lies on; with `whole`, only
/// when it runs the boundary's whole length.
fn edge_side(solid: &Solid, e: usize, s: &BsplineSurface, whole: bool) -> Option<Side> {
    let edge = &solid.edges[e];
    let tol = size_tol(s).max(1e-6) * 10.0;
    let [[u0, u1], [v0, v1]] = s.domain();
    let (du, dv) = ((u1 - u0) * 1e-5, (v1 - v0) * 1e-5);
    let pts: Vec<DVec3> = (0..=8)
        .map(|k| edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / 8.0))
        .collect();
    let uvs: Vec<DVec2> = pts.iter().map(|p| s.project(*p)).collect();
    if pts
        .iter()
        .zip(&uvs)
        .any(|(p, uv)| s.eval(*uv).distance(*p) > tol)
    {
        return None;
    }
    let sides = [
        (Side::UMin, DVec2::new(u0, v0), DVec2::new(u0, v1)),
        (Side::UMax, DVec2::new(u1, v0), DVec2::new(u1, v1)),
        (Side::VMin, DVec2::new(u0, v0), DVec2::new(u1, v0)),
        (Side::VMax, DVec2::new(u0, v1), DVec2::new(u1, v1)),
    ];
    for (side, a, b) in sides {
        let on = uvs.iter().zip(&pts).all(|(uv, p)| {
            let near = match side {
                Side::UMin => (uv.x - u0).abs() <= du,
                Side::UMax => (uv.x - u1).abs() <= du,
                Side::VMin => (uv.y - v0).abs() <= dv,
                Side::VMax => (uv.y - v1).abs() <= dv,
            };
            // Projections onto a collapsed boundary may wander: the point
            // on the boundary curve decides.
            near || {
                let iso = match side {
                    Side::UMin => s.eval(DVec2::new(u0, uv.y)),
                    Side::UMax => s.eval(DVec2::new(u1, uv.y)),
                    Side::VMin => s.eval(DVec2::new(uv.x, v0)),
                    Side::VMax => s.eval(DVec2::new(uv.x, v1)),
                };
                iso.distance(*p) <= tol
            }
        });
        if !on {
            continue;
        }
        if whole {
            let (pa, pb) = (s.eval(a), s.eval(b));
            let (ea, eb) = (pts[0], pts[pts.len() - 1]);
            let spans = (ea.distance(pa) <= tol && eb.distance(pb) <= tol)
                || (ea.distance(pb) <= tol && eb.distance(pa) <= tol);
            if !spans {
                continue;
            }
        }
        return Some(side);
    }
    None
}

/// The curve or surface `r` stands for, as B-splines: one curve (an edge,
/// a wire of one edge, a sketch element), or one face of any surface type
/// ([`face_surface`]: a free-form face as it is, any other face as the
/// B-spline form of its surface over the face).
pub fn input(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<Input, Failure> {
    let mut geo = crate::wireframe::Geo::default();
    crate::wireframe::gather(doc, built, body_of, r, &mut geo)?;
    if !geo.points.is_empty() || !geo.planes.is_empty() {
        return Err("err_ff_input".into());
    }
    match (geo.curves.as_slice(), geo.faces.as_slice()) {
        ([piece], []) => kangal_kernel::gsd_surface::to_bspline(piece)
            .map(Input::Curve)
            .map_err(|_| "err_ff_degenerate".into()),
        ([], [(body, f)]) => {
            let s = face_surface(&body.solid, *f)?;
            let open = untrimmed(&body.solid, *f, &s);
            Ok(Input::Surface(s, open))
        }
        ([], []) => Err("err_ff_input".into()),
        _ => Err("err_ff_one_element".into()),
    }
}

/// The failure of a surface or curve that has no B-spline form here.
fn not_convertible(why: impl std::fmt::Display) -> Failure {
    Failure {
        key: "err_ff_not_bspline",
        detail: Some(Detail::raw(why.to_string())),
    }
}

/// The B-spline surface of face `f` of `solid` (every face a freeform tool can
/// be given, not only free-form ones). A B-spline face keeps its whole surface
/// (a trimmed face is rebuilt whole, as before). Any other face becomes the
/// exact B-spline form of its surface over the parameter box of its loops: a
/// plane and an extruded spline non-rational, a cylinder, cone, sphere or torus
/// rational (exact; the tools that need a non-rational surface fit it with
/// [`polynomial_surface`]). A face whose surface has no such form is refused
/// with the reason (`err_ff_not_bspline`).
pub fn face_surface(solid: &Solid, f: usize) -> Result<BsplineSurface, Failure> {
    let face = &solid.faces[f];
    if let Surface::Bspline(s) = &face.surface {
        return Ok((**s).clone());
    }
    let samples = kangal_kernel::uv::edge_samples(solid, kangal_kernel::CIRCLE_SEGMENTS);
    let mut loops = Vec::with_capacity(face.loops.len());
    for l in &face.loops {
        loops.push(kangal_kernel::uv::loop_uv(face, l, &samples).map_err(not_convertible)?);
    }
    kangal_kernel::uv::align_holes(&face.surface, &mut loops);
    let mut lo = DVec2::splat(f64::INFINITY);
    let mut hi = DVec2::splat(f64::NEG_INFINITY);
    for q in loops.iter().flatten() {
        lo = lo.min(q.uv);
        hi = hi.max(q.uv);
    }
    if !(lo.is_finite() && hi.is_finite() && hi.x > lo.x && hi.y > lo.y) {
        return Err(not_convertible("the face has no area in its parameters"));
    }
    let (u, v) = ([lo.x, hi.x], [lo.y, hi.y]);
    match &face.surface {
        Surface::Extrusion(x) => {
            // A planar spline swept straight: the spline in u, a line in v.
            let c = x.curve.to_clamped();
            let fr = x.frame;
            let n = c.points().len();
            let mut points = Vec::with_capacity(2 * n);
            let mut weights = Vec::with_capacity(2 * n);
            for (i, p) in c.points().iter().enumerate() {
                let q = fr.origin + fr.x * p.x + fr.y * p.y;
                points.push(q + fr.z * v[0]);
                points.push(q + fr.z * v[1]);
                let w = c.weights().map_or(1.0, |w| w[i]);
                weights.push(w);
                weights.push(w);
            }
            let whole = BsplineSurface::new(
                [c.degree(), 1],
                [c.knots().to_vec(), vec![v[0], v[0], v[1], v[1]]],
                [n, 2],
                points,
                c.weights().is_some().then_some(weights),
            )
            .map_err(not_convertible)?;
            let [cu, _] = whole.domain();
            let u = [u[0].max(cu[0]), u[1].min(cu[1])];
            if u[1] - u[0] >= cu[1] - cu[0] - 1e-12 {
                Ok(whole)
            } else {
                whole.sub_patch(u, v).map_err(not_convertible)
            }
        }
        Surface::Sweep(x) => {
            let b = x
                .to_bspline()
                .ok_or_else(|| not_convertible("a swept surface with no B-spline form"))?;
            b.sub_patch(u, v).map_err(not_convertible)
        }
        other => BsplineSurface::from_surface(other, u, v)
            .map(|p| p.surface)
            .map_err(not_convertible),
    }
}

/// `s` as a non-rational, non-periodic B-spline on the same parameters:
/// itself when it is one, a periodic one opened at its seam, a rational one
/// fitted within a small share of its size (the tools of the shape kernel
/// that move control points take no weights). Refused with the deviation
/// reached when the fit does not get there.
pub fn polynomial_surface(s: &BsplineSurface) -> Result<BsplineSurface, Failure> {
    let open = if s.periodic().iter().any(|p| *p) {
        let [u, v] = s.domain();
        s.sub_patch(u, v).map_err(not_convertible)?
    } else {
        s.clone()
    };
    if open.weights().is_none() {
        return Ok(open);
    }
    let [du, dv] = open.domain();
    let spans = |d: usize| (open.count()[d] - open.degree()[d]).max(1);
    let space = |d: usize, r: [f64; 2]| {
        kangal_kernel::bspline::KnotSpace::uniform(3, r[0], r[1], spans(d), false)
            .map_err(not_convertible)
    };
    let point = |uv: DVec2| open.eval(uv);
    let target = kangal_kernel::bspline::FitTarget {
        point: &point,
        weight: None,
    };
    kangal_kernel::bspline::BsplineSurface::approximate(
        &target,
        space(0, du)?,
        space(1, dv)?,
        size_tol(&open),
    )
    .map(|fit| fit.surface)
    .map_err(not_convertible)
}

/// `c` as a non-rational, clamped B-spline: itself when it is one, else
/// fitted within a small share of its size (an arc, a circle).
pub fn polynomial_curve(c: &BsplineCurve) -> Result<BsplineCurve, Failure> {
    if c.weights().is_none() && !c.is_periodic() {
        return Ok(c.clone());
    }
    if c.weights().is_none() {
        return Ok(c.to_clamped());
    }
    let [a, b] = c.domain();
    let (lo, hi) = c
        .points()
        .iter()
        .fold((c.points()[0], c.points()[0]), |(l, h), p| {
            (l.min(*p), h.max(*p))
        });
    let tol = (lo.distance(hi) * 1e-6).max(1e-7);
    BsplineCurve::approximate(|t| c.eval(t), a, b, false, 3, tol)
        .map(|fit| fit.curve)
        .map_err(not_convertible)
}

/// The untrimmed B-spline surface edge reference `r` bounds, and which of
/// its boundaries the edge is. Refused with a hint when the edge is no whole
/// iso-boundary of an untrimmed B-spline face.
pub fn boundary(
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<(BsplineSurface, Side), Failure> {
    let _ = built;
    let Reference::Sub(name) = r else {
        return Err("err_ff_pick_edge".into());
    };
    let owner = *r.features().last().ok_or("err_ref_missing")?;
    let body = body_of(owner).ok_or("err_upstream")?;
    let SubRef::Edge(e) = body.resolve(name)? else {
        return Err("err_ff_pick_edge".into());
    };
    let solid = &body.solid;
    // The first reason a face of the edge was refused, when none takes it.
    let mut refused: Option<Failure> = None;
    for (f, face) in solid.faces.iter().enumerate() {
        if !face.loops.iter().flatten().any(|ce| ce.edge == e) {
            continue;
        }
        // Any face type: its B-spline form, fitted without weights when it is
        // rational (a cylinder or a rational net is matched without a Rebuild
        // first).
        let s = match face_surface(solid, f).and_then(|s| polynomial_surface(&s)) {
            Ok(s) => s,
            Err(why) => {
                refused.get_or_insert(why);
                continue;
            }
        };
        if !untrimmed(solid, f, &s) {
            continue;
        }
        if let Some(side) = edge_side(solid, e, &s, true) {
            return Ok((s, side));
        }
    }
    Err(refused.unwrap_or_else(|| "err_ff_not_iso".into()))
}

/// The B-spline surface a target edge `r` lies on, which of its boundaries the
/// edge runs along, and the edge's two ends when it is not that whole boundary
/// of an untrimmed face: a face trimmed elsewhere, or an edge that is only part
/// of a side, is met along the edge's own stretch. Refused with a hint when the
/// edge lies on no iso-boundary of any of its faces' surfaces.
pub fn target_boundary(
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<(BsplineSurface, Side, Option<[DVec3; 2]>), Failure> {
    if let Ok((s, side)) = boundary(built, body_of, r) {
        return Ok((s, side, None));
    }
    let Reference::Sub(name) = r else {
        return Err("err_ff_pick_edge".into());
    };
    let owner = *r.features().last().ok_or("err_ref_missing")?;
    let body = body_of(owner).ok_or("err_upstream")?;
    let SubRef::Edge(e) = body.resolve(name)? else {
        return Err("err_ff_pick_edge".into());
    };
    let solid = &body.solid;
    let mut refused: Option<Failure> = None;
    for (f, face) in solid.faces.iter().enumerate() {
        if !face.loops.iter().flatten().any(|ce| ce.edge == e) {
            continue;
        }
        let s = match face_surface(solid, f).and_then(|s| polynomial_surface(&s)) {
            Ok(s) => s,
            Err(why) => {
                refused.get_or_insert(why);
                continue;
            }
        };
        if s.periodic().iter().any(|p| *p) {
            continue;
        }
        if let Some(side) = edge_side(solid, e, &s, false) {
            let edge = &solid.edges[e];
            return Ok((s, side, Some([edge.eval(edge.t0), edge.eval(edge.t1)])));
        }
    }
    Err(refused.unwrap_or_else(|| "err_ff_not_iso".into()))
}

// ---------------------------------------------------------------------------
// Rebuild (Control Points: freeform_points.rs)
// ---------------------------------------------------------------------------

/// The most control points per direction a Rebuild goes to by itself.
const MOST_POINTS: u32 = 60;

/// How near a Rebuild follows the part of a face inside its outline before it
/// is refitted, mm.
const USED_PART: f64 = 1e-3;

/// What a Rebuild makes, named for `feature`.
pub fn rebuild(
    doc: &Document,
    built: &Build,
    def: &Rebuild,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Made, Failure> {
    let r = def.element.as_ref().ok_or("err_ff_missing")?;
    let mut input = input(doc, built, body_of, r)?;
    let mut lost = 0.0;
    if let (true, Input::Surface(_, false)) = (def.used_part, &input) {
        let mut geo = crate::wireframe::Geo::default();
        crate::wireframe::gather(doc, built, body_of, r, &mut geo)?;
        let (body, f) = geo.faces.first().ok_or("err_ff_input")?;
        let part = kangal_kernel::used_part::used_part(&body.solid, *f, USED_PART)
            .map_err(crate::freeform_match_sides::part_failure)?;
        lost = part.deviation;
        input = Input::Surface(part.surface, true);
    }
    let fit = |count: [u32; 2]| -> Result<(Body, f64), Failure> {
        match &input {
            Input::Curve(c) => {
                let fit = rebuild_curve(
                    c,
                    count[0] as usize,
                    def.degree[0] as usize,
                    [def.pins[0].kernel(), def.pins[1].kernel()],
                )
                .map_err(shape_failure)?;
                Ok((wire(feature, fit.result)?, fit.deviation))
            }
            Input::Surface(s, _) => {
                let fit = rebuild_surface(
                    s,
                    count.map(|n| n as usize),
                    def.degree.map(|p| p as usize),
                    def.pin_boundary,
                )
                .map_err(shape_failure)?;
                Ok((sheet(feature, fit.result)?, fit.deviation + lost))
            }
        }
    };
    let mut count = def.count;
    let mut made = fit(count)?;
    let mut note = None;
    if let Some(within) = def.within {
        if !(within.is_finite() && within > 0.0) {
            return Err("err_bad_value".into());
        }
        while made.1 > within {
            let more = count.map(|n| (n + (n / 4).max(1)).min(MOST_POINTS));
            if more == count || kangal_kernel::interrupt::stopped() {
                note = Some("warn_ff_rebuild_within".into());
                break;
            }
            count = more;
            made = fit(count)?;
        }
    }
    let (body, deviation) = made;
    Ok(Made {
        body,
        note,
        reading: Reading {
            deviation: Some(deviation),
            count: def.within.map(|_| count),
            ..Reading::default()
        },
    })
}

// ---------------------------------------------------------------------------
// Matches
// ---------------------------------------------------------------------------

fn curve_of(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<BsplineCurve, Failure> {
    match input(doc, built, body_of, r)? {
        Input::Curve(c) => Ok(c),
        Input::Surface(..) => Err("err_ff_need_curve".into()),
    }
}

/// `t` cut off at its place nearest `at`, and the end it has there: the
/// piece that runs out of that end the way `into` goes, or the other one.
fn up_to(
    t: &BsplineCurve,
    at: DVec3,
    into: DVec3,
    other_way: bool,
) -> Result<(BsplineCurve, CurveEnd), Failure> {
    let [a, b] = t.domain();
    let x = t.closest(at).0;
    let least = 1e-6 * (b - a);
    let forward = (t.d1(x).dot(into) >= 0.0) != other_way;
    // At an end of the target there is one piece only.
    let (piece, end) = if (forward && x - a > least) || b - x <= least {
        (t.segment(a, x), CurveEnd::End)
    } else {
        (t.segment(x, b), CurveEnd::Start)
    };
    Ok((piece.map_err(|_| "err_ff_failed")?, end))
}

/// What a Match Curve makes, named for `feature`.
pub fn match_curve(
    doc: &Document,
    built: &Build,
    def: &MatchCurve,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Made, Failure> {
    let c = curve_of(
        doc,
        built,
        body_of,
        def.curve.as_ref().ok_or("err_ff_missing")?,
    )?;
    // An arc or circle (rational) is fitted without weights: the match
    // moves control points only. The target stays exact.
    let c = polynomial_curve(&c)?;
    let t = curve_of(
        doc,
        built,
        body_of,
        def.target.as_ref().ok_or("err_ff_missing")?,
    )?;
    let end = def.end.kernel();
    let [a, b] = c.domain();
    let p = c.eval(if end == CurveEnd::Start { a } else { b });
    let (t, target_end) = match &def.at {
        Some(r) => {
            let at = crate::wireframe::point(doc, built, body_of, r)?;
            // Into the curve at the end that moves.
            let into = match end {
                CurveEnd::Start => c.d1(a),
                CurveEnd::End => -c.d1(b),
            };
            up_to(&t, at, into, def.other_way)?
        }
        None => {
            let [ta, tb] = t.domain();
            let start = t.eval(ta).distance(p) <= t.eval(tb).distance(p);
            (
                t,
                if start {
                    CurveEnd::Start
                } else {
                    CurveEnd::End
                },
            )
        }
    };
    let order = def.order.order();
    // The target's end and its direction out of the curve it ends: the
    // tangent is oriented by the target, not guessed from the curve's
    // turn (a sharp turn of 90 degrees or more matched backwards).
    let result =
        match_curve_to(&c, end, &t, target_end, order, def.keep_other).map_err(shape_failure)?;
    // Read at the junction: out of the target, into the curve (so a
    // matched start reads as the target's end running on into it).
    let continuity = curve_end_continuity(&t, target_end, &result, end).ok();
    Ok(Made {
        body: wire(feature, result)?,
        note: None,
        reading: Reading {
            continuity,
            order: Some(def.order),
            ..Reading::default()
        },
    })
}

/// The boundary curve of `s` at `side`.
pub fn side_curve(s: &BsplineSurface, side: Side) -> Option<BsplineCurve> {
    let [[u0, u1], [v0, v1]] = s.domain();
    match side {
        Side::UMin => s.iso(0, u0),
        Side::UMax => s.iso(0, u1),
        Side::VMin => s.iso(1, v0),
        Side::VMax => s.iso(1, v1),
    }
    .ok()
}

/// The continuity of `a` and `b` along `b`'s `side` boundary. A surface
/// with no normal at a point of the edge (collapsed there) is an error
/// with its own message (`err_ff_no_normal`), never a perfect reading.
pub fn surface_continuity(
    a: &BsplineSurface,
    b: &BsplineSurface,
    side: Side,
) -> Result<Continuity, Failure> {
    let edge = side_curve(b, side).ok_or("err_ff_failed")?;
    edge_continuity(&edge, [(a, EdgeUv::Project), (b, EdgeUv::Project)], 24).map_err(shape_failure)
}

/// What a freeform feature makes; `None` for any other kind.
pub fn make(
    doc: &Document,
    built: &Build,
    kind: &crate::doc::FeatureKind,
    feature: FeatureId,
    body_of: BodyOf,
) -> Option<Result<Made, Failure>> {
    use crate::doc::FeatureKind as K;
    Some(match kind {
        K::Rebuild(x) => rebuild(doc, built, x, feature, body_of),
        K::ControlPoints(x) => control_points(doc, built, x, feature, body_of),
        K::MatchCurve(x) => match_curve(doc, built, x, feature, body_of),
        K::MatchSurface(x) => crate::freeform_match::match_surface(built, x, feature, body_of),
        _ => return None,
    })
}

/// Is `kind` one of the freeform features?
pub fn is_freeform(kind: &crate::doc::FeatureKind) -> bool {
    use crate::doc::FeatureKind as K;
    matches!(
        kind,
        K::Rebuild(_) | K::ControlPoints(_) | K::MatchCurve(_) | K::MatchSurface(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_laws_fall_off_from_one_to_their_shape() {
        for law in CpLaw::ALL {
            assert_eq!(law.weight(0.0), 1.0);
        }
        assert_eq!(CpLaw::Constant.weight(0.9), 1.0);
        // Every law is exactly zero at the reach and beyond.
        for law in CpLaw::ALL {
            assert_eq!(law.weight(1.0), 0.0, "{law:?} at the reach");
            assert_eq!(law.weight(1.5), 0.0, "{law:?} beyond the reach");
            assert_eq!(law.weight(f64::NAN), 0.0, "{law:?} at NaN");
        }
        assert!((CpLaw::Linear.weight(0.5) - 0.5).abs() < 1e-12);
        assert!(CpLaw::Concave.weight(0.5) < CpLaw::Linear.weight(0.5));
        assert!(CpLaw::Convex.weight(0.5) > CpLaw::Linear.weight(0.5));
        assert!((CpLaw::Bell.weight(0.5) - 0.5).abs() < 1e-12);
        assert!(CpLaw::Bell.weight(0.99) < 1e-3);
    }

    fn flat(n: usize, m: usize) -> BsplineSurface {
        let knots = |c: usize| {
            let p = 3.min(c - 1);
            let mut k = vec![0.0; p + 1];
            for i in 1..c - p {
                k.push(i as f64 / (c - p) as f64);
            }
            k.extend(vec![1.0; p + 1]);
            k
        };
        let pts = (0..n)
            .flat_map(|i| (0..m).map(move |j| DVec3::new(i as f64 * 10.0, j as f64 * 10.0, 0.0)))
            .collect();
        BsplineSurface::new(
            [3.min(n - 1), 3.min(m - 1)],
            [knots(n), knots(m)],
            [n, m],
            pts,
            None,
        )
        .unwrap()
    }

    /// The ring at the reach never moves, for every law; a reach that ends on
    /// the open boundary leaves the boundary in place.
    #[test]
    fn no_law_moves_the_ring_at_the_reach() {
        let input = Input::Surface(flat(7, 7), true);
        for law in CpLaw::ALL {
            for radius in 0..=4u32 {
                let edit = CpEdit {
                    index: [3, 3],
                    mode: CpMode::Normal,
                    law,
                    radius,
                    distance: 5.0,
                    ..CpEdit::default()
                };
                let Some(Ok(Input::Surface(s, _))) = apply_edits(&input, &[edit], None) else {
                    panic!("applied");
                };
                assert!(
                    (s.point(3, 3).z.abs() - 5.0).abs() < 1e-9,
                    "{law:?} {radius}"
                );
                for i in 0..7usize {
                    for j in 0..7usize {
                        let d = i.abs_diff(3).max(j.abs_diff(3)) as u32;
                        if d > 0 && d >= radius {
                            assert_eq!(s.point(i, j).z, 0.0, "{law:?} reach {radius} at {i},{j}");
                        }
                    }
                }
                if radius == 3 {
                    // The reach ends on the boundary: the boundary stays.
                    for k in 0..7 {
                        assert_eq!(s.point(0, k).z, 0.0);
                        assert_eq!(s.point(6, k).z, 0.0);
                    }
                }
            }
        }
    }

    #[test]
    fn a_bell_edit_in_normal_mode_raises_a_bump() {
        let input = Input::Surface(flat(6, 5), true);
        let edit = CpEdit {
            index: [2, 2],
            mode: CpMode::Normal,
            law: CpLaw::Bell,
            radius: 2,
            distance: 4.0,
            ..CpEdit::default()
        };
        let Some(Ok(Input::Surface(s, _))) = apply_edits(&input, &[edit.clone()], None) else {
            panic!("applied");
        };
        assert!((s.point(2, 2).z.abs() - 4.0).abs() < 1e-9);
        assert!(
            (s.point(3, 2).z.abs() - 2.0).abs() < 1e-9,
            "half at one step"
        );
        assert_eq!(s.point(4, 2).z, 0.0, "at the reach: unmoved");
        assert_eq!(s.point(5, 2).z, 0.0, "beyond the reach");
        assert_eq!(s.point(2, 2).x, 20.0, "along the normal only");
        // Out of the net: refused.
        let out = CpEdit {
            index: [6, 0],
            ..edit
        };
        assert!(apply_edits(&input, &[out], None).is_none());
    }

    #[test]
    fn an_edit_and_its_image_in_a_plane() {
        // 7 by 5 points over x from 0 to 60; the plane at x = 30.
        let input = Input::Surface(flat(7, 5), true);
        let plane = |x: f64| kangal_kernel::geom::Plane {
            origin: DVec3::new(x, 0.0, 0.0),
            x: DVec3::Y,
            y: DVec3::Z,
        };
        let mirror = Mirror::about(&plane(30.0), &input).unwrap();
        assert!(Mirror::about(&plane(33.0), &input).is_err());
        let edit = CpEdit {
            index: [1, 2],
            mode: CpMode::Plane,
            law: CpLaw::Constant,
            radius: 3,
            distance: 0.0,
            vector: [2.0, 0.0, 6.0],
            ..CpEdit::default()
        };
        let Some(Ok(Input::Surface(s, _))) = apply_edits(&input, &[edit], Some(&mirror)) else {
            panic!("applied");
        };
        let moved =
            |i: usize, j: usize| s.point(i, j) - DVec3::new(10.0 * i as f64, 10.0 * j as f64, 0.0);
        assert!(moved(1, 2).distance(DVec3::new(2.0, 0.0, 6.0)) < 1e-12);
        for i in 0..7 {
            for j in 0..5 {
                let (a, b) = (moved(i, j), moved(6 - i, j));
                assert!(a.distance(DVec3::new(-b.x, b.y, b.z)) < 1e-12, "{i},{j}");
            }
        }
        // Reached from both sides, a point goes no further than from one;
        // a point on the plane stays on it.
        assert!((moved(3, 2).z - 6.0).abs() < 1e-12 && moved(3, 2).x == 0.0);
    }
}
