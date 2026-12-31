// SPDX-License-Identifier: AGPL-3.0-or-later
//! B-spline and NURBS curves and surfaces (docs/design/bspline.md).
//!
//! The foundation for geometry that is not a line, circle, ellipse, plane,
//! cylinder, cone, sphere or torus: fillet and chamfer faces along general
//! edges, and fitted intersection curves. Nothing in the B-rep uses it yet.
//!
//! One generic curve implementation [`Bspline<P>`] over the point type:
//! [`BsplineCurve`] in 3D and [`BsplineCurve2`] in the plane (parameter-space
//! curves, sketch profiles). A curve of degree `p` has `n` control points
//! `P_i`, optional positive weights `w_i` (rational = NURBS when present) and
//! `n + p + 1` non-decreasing knots `u_0 ≤ … ≤ u_{n+p}`:
//!
//! `C(t) = Σ N_{i,p}(t) w_i P_i / Σ N_{i,p}(t) w_i`, `t ∈ [u_p, u_n]`,
//!
//! with the basis functions `N_{i,p}` of the Cox–de Boor recursion. Two forms:
//!
//! - **clamped** (open): the first and the last `p + 1` knots are equal, so
//!   the curve starts at `P_0` and ends at `P_{n-1}`;
//! - **periodic** (closed): `m = n − p` distinct control points, the last `p`
//!   points (and weights) repeat the first `p`, and the knot vector is
//!   periodic, `u_{i+m} = u_i + T` with the period `T = u_n − u_p`. The curve
//!   is closed and as smooth at the seam as at any simple knot.
//!
//! Every value is checked at construction ([`BsplineError`]); a `Bspline`
//! that exists is valid. Rational curves are evaluated in homogeneous
//! coordinates `(wP, w)` with the quotient rule; refinement works on the
//! homogeneous points, so it is exact for NURBS too.
//!
//! | File | Holds |
//! |------|-------|
//! | `mod.rs` | the curve type, validation, evaluation and derivatives |
//! | `refine.rs` | knot insertion, segments and splitting, Bezier pieces, degree elevation, reversal |
//! | `query.rs` | bounding box, tessellation, closest point, arc length, curvature |
//! | `fit.rs` | interpolation through points and adaptive approximation |
//! | `fit_points.rs` | the cubic through many points, and a smoother one within a tolerance of them |
//! | `fair.rs` | a cubic with even bend within a bound |
//! | `space.rs` | spline spaces of one direction, the least-squares projector |
//! | `fit_surf.rs` | grid interpolation, grid and adaptive surface fits |
//! | `offset.rs` | the fitted offset of a free-form surface |
//! | `compat.rs` | compatible curves (common degree and knots), joined chains |
//! | `skin.rs` | skinning through sections with coupling, Coons patches |
//! | `conic.rs` | exact NURBS form of lines, circles and ellipses |
//! | `surf.rs` | the tensor-product surface and the exact form of the analytic surfaces |
//! | `trace.rs` | marched surface / surface intersection fitted to a curve and two pcurves |
//! | `ways.rs` | a curve by control points, an end that follows a neighbour |
//! | `isect2.rs` | intersections of planar curves |
//! | `shape.rs` | freeform shape tools: knot removal, degree reduction, rebuild, curve matching, curvature comb |
//! | `lighter.rs` | fewer control points within a sure bound, for lines that share their knots |
//! | `match_surface.rs` | a boundary of a surface matched to another one |
//! | `continuity.rs` | how curve ends and faces along an edge continue each other |
//!
//! Written from the published mathematics (de Boor's algorithm, the Cox–de
//! Boor recursion, Boehm's knot insertion, global interpolation with
//! averaged knots, rational quadratic conic arcs).

mod closest;
mod closing;
mod compat;
mod conic;
mod continuity;
mod fair;
mod fit;
mod fit_points;
mod fit_scatter;
mod fit_surf;
mod hermite;
mod isect2;
mod knot_lines;
mod lighter;
mod match_sides;
mod match_surface;
mod offset;
pub mod query;
mod refine;
mod rims;
mod shape;
mod skin;
mod snap;
mod space;
mod surf;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fit;
#[cfg(test)]
mod tests_shape;
#[cfg(test)]
pub(crate) mod tests_surf;
mod trace;
mod ways;

pub use compat::{join_chain, make_compatible};
pub use conic::{ArcMap, ParamMap};
pub use continuity::{curve_end_continuity, edge_continuity};
pub use fair::{even_out, Evened};
pub use fit::{Approximation, Interpolation, Parametrization};
pub use fit_scatter::{
    fit_scattered, pull_to_points, FlatMap, PullOptions, Pulled, ScatterError, ScatterOptions,
    Scattered,
};
pub use fit_surf::{FitTarget, FittedSurface, MAX_FIT_COUNT};
pub use hermite::PointDerivatives;
pub use isect2::{Contact, Hit2};
pub(crate) use knot_lines::bspline_breaks;
pub use knot_lines::knot_crossings;
pub use lighter::{lighter, lighter_curve, lines_of, with_lines, Lighter, Lines};
pub use match_sides::{match_sides, Give, MatchedSides, Rim, SideGoal};
pub use match_surface::{match_surface_edge, match_surface_edge_on};
pub use offset::{offset_sweep, OffsetFitError, CURVATURE_MARGIN, OFFSET_DEGREE, OFFSET_TOLERANCE};
pub use rims::{half_way, BoundaryRim, FaceRim};
pub use shape::{
    basis_at, comb_lines, comb_sample, comb_samples, comb_scale, curvature_comb, curve_derivatives,
    match_curve_end, match_curve_end_oriented, match_curve_to, rebuild_curve, rebuild_surface,
    reduce_degree, reduce_surface_degree, remove_knots, remove_surface_knots, CombLine, CombSample,
    Continuity, CurveEnd, Deviation, EdgeUv, EndPin, Fitted, Jet, KnotRemoval, ShapeError, Side,
    CURVATURE_FLOOR, MAX_CURVE_ORDER, MAX_SURFACE_ORDER, RATE_FLOOR,
};
pub use skin::{
    coons, skin, skin_with_fields, Coupling, EndCondition, EndField, EndFields, Section, Skin,
    SkinError, SkinSpec, JOIN as SECTION_JOIN, TANGENT_BREAK,
};
pub use snap::{PatchSide, Snapped, SNAP_TOLERANCE};
pub use space::{KnotSpace, Projector};
pub use surf::{BsplineSurface, Patch, SurfaceError};
pub use trace::{
    fit_intersection, intersect_surfaces, march, FittedIntersection, Marched, TraceError,
};
pub use ways::{control_curve, follow_end, leaving};

use glam::{DVec2, DVec3};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fmt::Debug;
use std::ops::{Add, Div, Mul, Neg, Sub};

/// Highest supported degree.
pub const MAX_DEGREE: usize = 15;
const MAXP1: usize = MAX_DEGREE + 1;

/// The point type of a B-spline: a vector of a Euclidean space.
pub trait Vector:
    Copy
    + Debug
    + PartialEq
    + Default
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<f64, Output = Self>
    + Div<f64, Output = Self>
    + Neg<Output = Self>
    + Serialize
    + DeserializeOwned
    + Send
    + Sync
    + 'static
{
    const DIM: usize;
    const ZERO: Self;
    fn dot(self, o: Self) -> f64;
    fn min_by(self, o: Self) -> Self;
    fn max_by(self, o: Self) -> Self;
    fn finite(self) -> bool;
    fn coord(self, i: usize) -> f64;
    /// The vector with coordinates `c[0..DIM]`.
    fn from_coords(c: &[f64]) -> Self;
    fn norm(self) -> f64 {
        self.dot(self).sqrt()
    }
}

impl Vector for DVec2 {
    const DIM: usize = 2;
    const ZERO: Self = DVec2::ZERO;
    fn dot(self, o: Self) -> f64 {
        DVec2::dot(self, o)
    }
    fn min_by(self, o: Self) -> Self {
        DVec2::min(self, o)
    }
    fn max_by(self, o: Self) -> Self {
        DVec2::max(self, o)
    }
    fn finite(self) -> bool {
        self.is_finite()
    }
    fn coord(self, i: usize) -> f64 {
        self[i]
    }
    fn from_coords(c: &[f64]) -> Self {
        DVec2::new(c[0], c[1])
    }
}

impl Vector for DVec3 {
    const DIM: usize = 3;
    const ZERO: Self = DVec3::ZERO;
    fn dot(self, o: Self) -> f64 {
        DVec3::dot(self, o)
    }
    fn min_by(self, o: Self) -> Self {
        DVec3::min(self, o)
    }
    fn max_by(self, o: Self) -> Self {
        DVec3::max(self, o)
    }
    fn finite(self) -> bool {
        self.is_finite()
    }
    fn coord(self, i: usize) -> f64 {
        self[i]
    }
    fn from_coords(c: &[f64]) -> Self {
        DVec3::new(c[0], c[1], c[2])
    }
}

/// Why B-spline data or a B-spline operation was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum BsplineError {
    /// The degree is 0 or larger than [`MAX_DEGREE`].
    BadDegree { degree: usize },
    /// Fewer control points than `degree + 1` (periodic: fewer than 2
    /// distinct points).
    TooFewPoints { points: usize, needed: usize },
    /// The knot vector does not have `points + degree + 1` entries.
    KnotCount { expected: usize, found: usize },
    /// A knot, point or weight is NaN or infinite.
    NotFinite,
    /// `knots[index] < knots[index - 1]`.
    DecreasingKnots { index: usize },
    /// The knot at `index` repeats `multiplicity` times, more than `max`
    /// (`degree` inside the domain, `degree + 1` at the ends).
    KnotMultiplicity {
        index: usize,
        multiplicity: usize,
        max: usize,
    },
    /// A clamped curve's first or last `degree + 1` knots are not equal.
    NotClamped,
    /// The domain `[u_p, u_n]` is empty.
    EmptyDomain,
    /// The weights are not one per control point.
    WeightCount { expected: usize, found: usize },
    /// Weight `index` is not positive.
    BadWeight { index: usize },
    /// Periodic data whose last `degree` points, weights or knot spacings do
    /// not repeat the first ones.
    NotPeriodic(&'static str),
    /// Fitting: fewer points than the curve needs.
    TooFewFitPoints { found: usize, needed: usize },
    /// Fitting: point `index` coincides with the point before it.
    CoincidentPoints { index: usize },
    /// Fitting: a tangent direction is zero or not finite, or tangents were
    /// asked for a closed curve.
    BadTangent,
    /// A linear system of the operation is singular (degenerate input).
    Singular,
    /// A parameter outside the domain, or a range that is empty or longer
    /// than the period.
    BadParameter,
    /// The input has no exact NURBS form here (for example a marched
    /// intersection curve given to the exact conversion).
    Unsupported(&'static str),
    /// Approximation: the tolerance was not reached within the point budget;
    /// `deviation` is the best achieved.
    NotWithinTolerance { deviation: f64 },
}

impl std::fmt::Display for BsplineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BsplineError::BadDegree { degree } => {
                write!(f, "degree {degree} is not in 1..={MAX_DEGREE}")
            }
            BsplineError::TooFewPoints { points, needed } => {
                write!(f, "{points} control points, at least {needed} needed")
            }
            BsplineError::KnotCount { expected, found } => {
                write!(f, "{found} knots, {expected} expected")
            }
            BsplineError::NotFinite => write!(f, "a value is not finite"),
            BsplineError::DecreasingKnots { index } => write!(f, "knot {index} decreases"),
            BsplineError::KnotMultiplicity {
                index,
                multiplicity,
                max,
            } => write!(
                f,
                "knot {index} has multiplicity {multiplicity}, at most {max} allowed"
            ),
            BsplineError::NotClamped => write!(f, "the knot vector is not clamped"),
            BsplineError::EmptyDomain => write!(f, "the parameter domain is empty"),
            BsplineError::WeightCount { expected, found } => {
                write!(f, "{found} weights, {expected} expected")
            }
            BsplineError::BadWeight { index } => write!(f, "weight {index} is not positive"),
            BsplineError::NotPeriodic(what) => write!(f, "not periodic: {what}"),
            BsplineError::TooFewFitPoints { found, needed } => {
                write!(f, "{found} points to fit, at least {needed} needed")
            }
            BsplineError::CoincidentPoints { index } => {
                write!(f, "point {index} coincides with the point before it")
            }
            BsplineError::BadTangent => write!(f, "invalid tangent"),
            BsplineError::Singular => write!(f, "the fitting system is singular"),
            BsplineError::BadParameter => write!(f, "parameter outside the curve's domain"),
            BsplineError::Unsupported(what) => write!(f, "not supported: {what}"),
            BsplineError::NotWithinTolerance { deviation } => {
                write!(f, "tolerance not reached (deviation {deviation:e})")
            }
        }
    }
}

impl std::error::Error for BsplineError {}

/// A B-spline or NURBS curve; see the module documentation. Immutable and
/// always valid: operations return new curves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "BsplineData<P>", into = "BsplineData<P>", bound = "")]
pub struct Bspline<P: Vector> {
    degree: usize,
    knots: Vec<f64>,
    points: Vec<P>,
    weights: Option<Vec<f64>>,
    periodic: bool,
    /// What the queries keep of the curve once worked out.
    derived: closest::Derived<P>,
}

/// A 3D B-spline curve.
pub type BsplineCurve = Bspline<DVec3>;
/// A 2D B-spline curve (sketch profiles).
pub type BsplineCurve2 = Bspline<DVec2>;

/// The stored form of a [`Bspline`] (validated when read).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(bound = "")]
struct BsplineData<P: Vector> {
    degree: usize,
    knots: Vec<f64>,
    points: Vec<P>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    weights: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    periodic: bool,
}

impl<P: Vector> TryFrom<BsplineData<P>> for Bspline<P> {
    type Error = BsplineError;
    fn try_from(d: BsplineData<P>) -> Result<Self, BsplineError> {
        if d.periodic {
            Bspline::new_periodic(d.degree, d.knots, d.points, d.weights)
        } else {
            Bspline::new(d.degree, d.knots, d.points, d.weights)
        }
    }
}

impl<P: Vector> From<Bspline<P>> for BsplineData<P> {
    fn from(c: Bspline<P>) -> Self {
        BsplineData {
            degree: c.degree,
            knots: c.knots,
            points: c.points,
            weights: c.weights,
            periodic: c.periodic,
        }
    }
}

/// A homogeneous point `(w·P, w)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct H<P: Vector> {
    pub p: P,
    pub w: f64,
}

impl<P: Vector> H<P> {
    pub fn lerp(self, o: H<P>, a: f64) -> H<P> {
        H {
            p: self.p * (1.0 - a) + o.p * a,
            w: self.w * (1.0 - a) + o.w * a,
        }
    }

    pub fn point(self) -> P {
        self.p / self.w
    }

    /// The homogeneous coordinates `(w·P, w)` as an array (`DIM + 1` used).
    pub fn coords(self) -> [f64; 4] {
        let mut c = [0.0; 4];
        for (i, ci) in c.iter_mut().enumerate().take(P::DIM) {
            *ci = self.p.coord(i);
        }
        c[P::DIM] = self.w;
        c
    }

    pub fn from_coords(c: &[f64; 4]) -> H<P> {
        H {
            p: P::from_coords(&c[..P::DIM]),
            w: c[P::DIM],
        }
    }
}

/// Number of times `knots[i]` repeats, counting `i` and its equal neighbours.
fn multiplicity_at(knots: &[f64], i: usize) -> (usize, usize, usize) {
    let v = knots[i];
    let mut lo = i;
    while lo > 0 && knots[lo - 1] == v {
        lo -= 1;
    }
    let mut hi = i;
    while hi + 1 < knots.len() && knots[hi + 1] == v {
        hi += 1;
    }
    (lo, hi, hi - lo + 1)
}

fn check_common<P: Vector>(
    degree: usize,
    knots: &[f64],
    points: &[P],
    weights: Option<&[f64]>,
) -> Result<(), BsplineError> {
    if degree == 0 || degree > MAX_DEGREE {
        return Err(BsplineError::BadDegree { degree });
    }
    let n = points.len();
    if n < degree + 1 {
        return Err(BsplineError::TooFewPoints {
            points: n,
            needed: degree + 1,
        });
    }
    if knots.len() != n + degree + 1 {
        return Err(BsplineError::KnotCount {
            expected: n + degree + 1,
            found: knots.len(),
        });
    }
    if knots.iter().any(|k| !k.is_finite()) || points.iter().any(|p| !p.finite()) {
        return Err(BsplineError::NotFinite);
    }
    if let Some(i) = (1..knots.len()).find(|&i| knots[i] < knots[i - 1]) {
        return Err(BsplineError::DecreasingKnots { index: i });
    }
    if knots[n] <= knots[degree] {
        return Err(BsplineError::EmptyDomain);
    }
    if let Some(w) = weights {
        if w.len() != n {
            return Err(BsplineError::WeightCount {
                expected: n,
                found: w.len(),
            });
        }
        if w.iter().any(|w| !w.is_finite()) {
            return Err(BsplineError::NotFinite);
        }
        if let Some(index) = w.iter().position(|&w| w <= 0.0) {
            return Err(BsplineError::BadWeight { index });
        }
    }
    Ok(())
}

impl<P: Vector> Bspline<P> {
    /// A clamped curve: `points.len() + degree + 1` knots whose first and last
    /// `degree + 1` are equal, inner knots repeated at most `degree` times,
    /// `weights` (if any) positive, one per point.
    pub fn new(
        degree: usize,
        knots: Vec<f64>,
        points: Vec<P>,
        weights: Option<Vec<f64>>,
    ) -> Result<Self, BsplineError> {
        check_common(degree, &knots, &points, weights.as_deref())?;
        let n = points.len();
        if knots[..=degree].iter().any(|&k| k != knots[degree])
            || knots[n..].iter().any(|&k| k != knots[n])
        {
            return Err(BsplineError::NotClamped);
        }
        // Inner knots: at most `degree` repeats (C0).
        let mut i = degree + 1;
        while i < n {
            let (_, hi, m) = multiplicity_at(&knots, i);
            if knots[i] != knots[n] && m > degree {
                return Err(BsplineError::KnotMultiplicity {
                    index: i,
                    multiplicity: m,
                    max: degree,
                });
            }
            i = hi + 1;
        }
        for (index, end) in [(0, degree), (n, n + degree)] {
            let (_, _, m) = multiplicity_at(&knots, end);
            if m > degree + 1 {
                return Err(BsplineError::KnotMultiplicity {
                    index,
                    multiplicity: m,
                    max: degree + 1,
                });
            }
        }
        Ok(Bspline {
            degree,
            knots,
            points,
            weights,
            periodic: false,
            derived: Default::default(),
        })
    }

    /// A periodic (closed) curve in its full form: `points[m + i] ==
    /// points[i]` (and the same for the weights) for `i < degree`, where
    /// `m = points.len() − degree ≥ 2`, and `knots[i + m] − knots[i]` equal
    /// to the period `knots[n] − knots[degree]` for every `i`. Every knot is
    /// repeated at most `degree` times.
    pub fn new_periodic(
        degree: usize,
        knots: Vec<f64>,
        points: Vec<P>,
        weights: Option<Vec<f64>>,
    ) -> Result<Self, BsplineError> {
        check_common(degree, &knots, &points, weights.as_deref())?;
        let n = points.len();
        let m = n - degree;
        if m < 2 {
            return Err(BsplineError::TooFewPoints {
                points: n,
                needed: degree + 2,
            });
        }
        if (0..degree).any(|i| points[m + i] != points[i]) {
            return Err(BsplineError::NotPeriodic(
                "the last points do not repeat the first",
            ));
        }
        if let Some(w) = &weights {
            if (0..degree).any(|i| w[m + i] != w[i]) {
                return Err(BsplineError::NotPeriodic(
                    "the last weights do not repeat the first",
                ));
            }
        }
        let period = knots[n] - knots[degree];
        let scale = knots.iter().fold(period.abs(), |s, k| s.max(k.abs()));
        if (0..knots.len() - m).any(|i| ((knots[i + m] - knots[i]) - period).abs() > 1e-12 * scale)
        {
            return Err(BsplineError::NotPeriodic(
                "the knot spacing is not periodic",
            ));
        }
        let mut i = 0;
        while i < knots.len() {
            let (_, hi, mult) = multiplicity_at(&knots, i);
            if mult > degree {
                return Err(BsplineError::KnotMultiplicity {
                    index: i,
                    multiplicity: mult,
                    max: degree,
                });
            }
            i = hi + 1;
        }
        Ok(Bspline {
            degree,
            knots,
            points,
            weights,
            periodic: true,
            derived: Default::default(),
        })
    }

    /// A periodic curve from its `m ≥ 2` distinct control points (and
    /// weights) and the `m + 1` knot values `u_0 ≤ … ≤ u_m` of one period
    /// (`T = u_m − u_0`; the domain is `[u_0, u_m]`).
    pub fn periodic(
        degree: usize,
        knots: &[f64],
        points: Vec<P>,
        weights: Option<Vec<f64>>,
    ) -> Result<Self, BsplineError> {
        let m = points.len();
        if m < 2 {
            return Err(BsplineError::TooFewPoints {
                points: m,
                needed: 2,
            });
        }
        if knots.len() != m + 1 {
            return Err(BsplineError::KnotCount {
                expected: m + 1,
                found: knots.len(),
            });
        }
        if let Some(w) = &weights {
            if w.len() != m {
                return Err(BsplineError::WeightCount {
                    expected: m,
                    found: w.len(),
                });
            }
        }
        let period = knots[m] - knots[0];
        let kk = |j: isize| {
            let q = j.div_euclid(m as isize);
            let r = j.rem_euclid(m as isize) as usize;
            knots[r] + period * q as f64
        };
        let full_knots: Vec<f64> = (0..m + 2 * degree + 1)
            .map(|i| kk(i as isize - degree as isize))
            .collect();
        let full_points: Vec<P> = (0..m + degree).map(|i| points[i % m]).collect();
        let full_weights = weights.map(|w| (0..m + degree).map(|i| w[i % m]).collect());
        Bspline::new_periodic(degree, full_knots, full_points, full_weights)
    }

    /// A Bezier curve (one span) over `[0, 1]`.
    pub fn bezier(points: Vec<P>, weights: Option<Vec<f64>>) -> Result<Self, BsplineError> {
        let p = points.len().saturating_sub(1);
        let knots = (0..2 * p + 2)
            .map(|i| if i <= p { 0.0 } else { 1.0 })
            .collect();
        Bspline::new(p, knots, points, weights)
    }

    /// Construction from refined homogeneous data that is valid by
    /// construction (it keeps the rationality of `like`).
    pub(crate) fn from_hom(
        degree: usize,
        knots: Vec<f64>,
        hp: &[H<P>],
        rational: bool,
        periodic: bool,
    ) -> Result<Self, BsplineError> {
        let (points, weights) = if rational {
            (
                hp.iter().map(|h| h.point()).collect(),
                Some(hp.iter().map(|h| h.w).collect()),
            )
        } else {
            (hp.iter().map(|h| h.p).collect(), None)
        };
        if periodic {
            Bspline::new_periodic(degree, knots, points, weights)
        } else {
            Bspline::new(degree, knots, points, weights)
        }
    }

    pub fn degree(&self) -> usize {
        self.degree
    }

    pub fn knots(&self) -> &[f64] {
        &self.knots
    }

    /// The control points (periodic curves: the full form, the last
    /// `degree` repeating the first).
    pub fn points(&self) -> &[P] {
        &self.points
    }

    pub fn weights(&self) -> Option<&[f64]> {
        self.weights.as_deref()
    }

    pub fn weight(&self, i: usize) -> f64 {
        self.weights.as_ref().map_or(1.0, |w| w[i])
    }

    pub fn is_rational(&self) -> bool {
        self.weights.is_some()
    }

    pub fn is_periodic(&self) -> bool {
        self.periodic
    }

    /// The parameter domain `[u_p, u_n]`.
    pub fn domain(&self) -> [f64; 2] {
        [self.knots[self.degree], self.knots[self.points.len()]]
    }

    /// The period of a periodic curve.
    pub fn period(&self) -> Option<f64> {
        self.periodic.then(|| {
            let [a, b] = self.domain();
            b - a
        })
    }

    /// Closed: periodic, or its ends coincide within the modelling tolerance.
    pub fn is_closed(&self) -> bool {
        self.periodic || (self.start() - self.end()).norm() <= crate::tol::LINEAR
    }

    pub fn start(&self) -> P {
        self.eval(self.domain()[0])
    }

    pub fn end(&self) -> P {
        self.eval(self.domain()[1])
    }

    /// `C'` at the start (right derivative).
    pub fn start_tangent(&self) -> P {
        self.d1(self.domain()[0])
    }

    /// `C'` at the end (left derivative).
    pub fn end_tangent(&self) -> P {
        self.d1(self.domain()[1])
    }

    pub(crate) fn hom(&self) -> Vec<H<P>> {
        (0..self.points.len())
            .map(|i| {
                let w = self.weight(i);
                H {
                    p: self.points[i] * w,
                    w,
                }
            })
            .collect()
    }

    /// The distinct knot values inside the domain, ends included, in order.
    pub fn breaks(&self) -> Vec<f64> {
        let [a, b] = self.domain();
        let mut out = vec![a];
        for &k in &self.knots[self.degree + 1..self.points.len()] {
            if k > *out.last().unwrap_or(&a) && k < b {
                out.push(k);
            }
        }
        out.push(b);
        out
    }

    /// `t` brought into the domain: wrapped for periodic curves (into
    /// `[a, b)`), clamped otherwise.
    pub fn normalize(&self, t: f64) -> f64 {
        let [a, b] = self.domain();
        if self.periodic {
            let r = a + (t - a).rem_euclid(b - a);
            if r >= b {
                a
            } else {
                r
            }
        } else {
            t.clamp(a, b)
        }
    }

    /// The knot span `i` (`u_i ≤ t < u_{i+1}`, `p ≤ i < n`) for `t` in the
    /// domain; the last non-empty span at the end.
    pub(crate) fn span(&self, t: f64) -> usize {
        let p = self.degree;
        let n = self.points.len();
        let k = &self.knots[p..n];
        (k.partition_point(|&u| u <= t) + p)
            .saturating_sub(1)
            .clamp(p, n - 1)
    }

    /// The values and the first two derivatives of the `p + 1` basis
    /// functions `N_{span-p..=span, p}` at `t` (Cox–de Boor triangle; the
    /// derivatives from the lower-degree functions).
    pub(crate) fn basis(&self, span: usize, t: f64) -> [[f64; MAXP1]; 3] {
        basis_ders(&self.knots, self.degree, span, t)
    }

    /// Homogeneous value and derivatives at `t` within `span`.
    pub(crate) fn hom_ders(&self, span: usize, t: f64) -> [H<P>; 3] {
        let p = self.degree;
        let b = self.basis(span, t);
        let mut out = [H { p: P::ZERO, w: 0.0 }; 3];
        for (r, i) in (span - p..=span).enumerate() {
            let w = self.weight(i);
            let wp = self.points[i] * w;
            for (k, o) in out.iter_mut().enumerate() {
                o.p = o.p + wp * b[k][r];
                o.w += w * b[k][r];
            }
        }
        out
    }

    /// Point and first and second derivatives at `t` evaluated on the
    /// polynomial piece of `span` (one-sided at the span's ends).
    pub(crate) fn ders_in(&self, span: usize, t: f64) -> [P; 3] {
        let [a0, a1, a2] = self.hom_ders(span, t);
        if self.weights.is_none() {
            return [a0.p, a1.p, a2.p];
        }
        // Quotient rule: C = A / W, C' = (A' − W'C) / W,
        // C'' = (A'' − 2W'C' − W''C) / W.
        let c0 = a0.p / a0.w;
        let c1 = (a1.p - c0 * a1.w) / a0.w;
        let c2 = (a2.p - c1 * (2.0 * a1.w) - c0 * a2.w) / a0.w;
        [c0, c1, c2]
    }

    /// `C(t)`, `C'(t)`, `C''(t)` (parameter normalised into the domain; at
    /// a knot the derivatives are those of the span to the right, at the
    /// end of a clamped curve those of the last span).
    pub fn ders(&self, t: f64) -> [P; 3] {
        let t = self.normalize(t);
        self.ders_in(self.span(t), t)
    }

    pub fn eval(&self, t: f64) -> P {
        let t = self.normalize(t);
        let span = self.span(t);
        let p = self.degree;
        let b = self.basis_values(span, t);
        let mut a = P::ZERO;
        let mut w = 0.0;
        for (r, &br) in b.iter().enumerate().take(p + 1) {
            let i = span - p + r;
            let wi = self.weight(i);
            a = a + self.points[i] * (wi * br);
            w += wi * br;
        }
        if self.weights.is_some() {
            a / w
        } else {
            a
        }
    }

    pub fn d1(&self, t: f64) -> P {
        self.ders(t)[1]
    }

    pub fn d2(&self, t: f64) -> P {
        self.ders(t)[2]
    }

    /// Only the values of the basis functions (de Boor's triangle).
    fn basis_values(&self, span: usize, t: f64) -> [f64; MAXP1] {
        basis_values(&self.knots, self.degree, span, t)
    }

    /// The curve with every control point mapped by `f`. Exact for affine
    /// maps (rigid motions, mirrors, scaling, also non-uniform): the
    /// weights and knots are kept.
    pub fn map_points<Q: Vector>(&self, f: impl Fn(P) -> Q) -> Bspline<Q> {
        Bspline {
            degree: self.degree,
            knots: self.knots.clone(),
            points: self.points.iter().map(|&p| f(p)).collect(),
            weights: self.weights.clone(),
            periodic: self.periodic,
            derived: Default::default(),
        }
    }

    /// Like [`Bspline::map_points`], with the index of every control point.
    pub fn map_points_indexed<Q: Vector>(&self, f: impl Fn(usize, P) -> Q) -> Bspline<Q> {
        Bspline {
            degree: self.degree,
            knots: self.knots.clone(),
            points: self
                .points
                .iter()
                .enumerate()
                .map(|(i, &p)| f(i, p))
                .collect(),
            weights: self.weights.clone(),
            periodic: self.periodic,
            derived: Default::default(),
        }
    }

    /// The same curve with its parameter shifted and scaled linearly so the
    /// domain becomes `[a, b]`.
    pub fn reparametrized(&self, a: f64, b: f64) -> Result<Self, BsplineError> {
        let [a0, b0] = self.domain();
        if !(a.is_finite() && b.is_finite() && b > a) {
            return Err(BsplineError::BadParameter);
        }
        let s = (b - a) / (b0 - a0);
        let knots = self.knots.iter().map(|&k| a + (k - a0) * s).collect();
        let (degree, points, weights) = (self.degree, self.points.clone(), self.weights.clone());
        if self.periodic {
            Bspline::new_periodic(degree, knots, points, weights)
        } else {
            Bspline::new(degree, knots, points, weights)
        }
    }
}

/// The values of `N_{span-p..=span, p}` at `t` (Cox–de Boor triangle).
#[inline]
pub(crate) fn basis_values(knots: &[f64], p: usize, span: usize, t: f64) -> [f64; MAXP1] {
    let mut n = [0.0; MAXP1];
    n[0] = 1.0;
    // The knots around the span: `at[p - 1]` starts it, `at[p]` ends it.
    let at = &knots[span + 1 - p..=span + p];
    for k in 1..=p {
        raise(at, p, k, t, &mut n);
    }
    n
}

/// One row of the triangle: the values of degree `k - 1` in `n` become those
/// of degree `k`.
#[inline(always)]
fn raise(at: &[f64], p: usize, k: usize, t: f64, n: &mut [f64; MAXP1]) {
    let mut saved = 0.0;
    let (low, high) = (&at[p - k..p], &at[p..p + k]);
    for ((n, low), high) in n.iter_mut().zip(low).zip(high) {
        let (left, right) = (t - low, high - t);
        let den = right + left;
        let temp = if den != 0.0 { *n / den } else { 0.0 };
        *n = saved + right * temp;
        saved = left * temp;
    }
    n[k] = saved;
}

/// Values, first and second derivatives of `N_{span-p..=span, p}` at `t`:
/// `N'_{i,k} = k (N_{i,k-1} / (u_{i+k} − u_i) − N_{i+1,k-1} / (u_{i+k+1} − u_{i+1}))`
/// applied once (first derivative from degree `p − 1`) and twice (second
/// derivative from degree `p − 2`).
///
/// Every point of a B-spline surface that a boolean, a projection or a
/// tessellation asks for comes through here: no more is computed or copied
/// than the last three rows of the triangle.
#[inline]
pub(crate) fn basis_ders(knots: &[f64], p: usize, span: usize, t: f64) -> [[f64; MAXP1]; 3] {
    let mut n = [0.0; MAXP1];
    n[0] = 1.0;
    let mut out = [[0.0; MAXP1]; 3];
    if p == 0 {
        out[0] = n;
        return out;
    }
    let at = &knots[span + 1 - p..=span + p];
    for k in 1..=p {
        if k + 1 == p {
            out[2] = lowered(at, p, k, &n);
        }
        if k == p {
            out[1] = lowered(at, p, k, &n);
        }
        raise(at, p, k, t, &mut n);
    }
    out[0] = n;
    if p >= 2 {
        out[2] = lowered(at, p, p, &out[2]);
    }
    out
}

/// The first two rows of [`basis_ders`].
#[inline]
pub(crate) fn basis_ders1(knots: &[f64], p: usize, span: usize, t: f64) -> [[f64; MAXP1]; 2] {
    let mut n = [0.0; MAXP1];
    n[0] = 1.0;
    let mut first = [0.0; MAXP1];
    if p == 0 {
        return [n, first];
    }
    let at = &knots[span + 1 - p..=span + p];
    for k in 1..=p {
        if k == p {
            first = lowered(at, p, k, &n);
        }
        raise(at, p, k, t, &mut n);
    }
    [n, first]
}

/// The derivatives of the functions of degree `k` from the values (or
/// derivatives) `lower` of those of degree `k - 1`. Each quotient serves the
/// two functions it lies between.
#[inline(always)]
fn lowered(at: &[f64], p: usize, k: usize, lower: &[f64; MAXP1]) -> [f64; MAXP1] {
    let mut d = [0.0; MAXP1];
    let degree = k as f64;
    let mut before = 0.0;
    let (low, high) = (&at[p - k..p], &at[p..p + k]);
    for (((d, lower), low), high) in d.iter_mut().zip(lower).zip(low).zip(high) {
        let den = high - low;
        let q = if den != 0.0 { lower / den } else { 0.0 };
        *d = degree * (before - q);
        before = q;
    }
    d[k] = degree * before;
    d
}

impl BsplineCurve {
    /// The curve moved by `t` (control points mapped; exact).
    pub fn transformed(&self, t: &crate::transform::Transform) -> BsplineCurve {
        self.map_points(|p| t.point(p))
    }
}

impl BsplineCurve2 {
    /// The planar curve placed in space by `f` (for example
    /// `|p| plane.point(p, h)`; exact for affine `f`).
    pub fn lift(&self, f: impl Fn(DVec2) -> DVec3) -> BsplineCurve {
        self.map_points(f)
    }
}
