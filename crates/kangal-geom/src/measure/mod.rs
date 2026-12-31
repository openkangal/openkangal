// SPDX-License-Identifier: AGPL-3.0-or-later
//! Measures of the exact geometry (docs/design/measure.md): lengths of
//! curves, area and centre of area of faces, volume, surface area and centre
//! of gravity of solids, area and centre of area of sheets, and closest points between points, curves and faces
//! ([`closest`]).
//!
//! Nothing here reads a display mesh. Every value carries `exact`:
//!
//! - **exact**: a closed form (line and circle lengths), or a fixed Gauss
//!   quadrature whose integrand along every boundary edge is a polynomial or
//!   a low-degree trigonometric polynomial of the edge parameter, which it
//!   integrates to rounding error (faces whose edges are iso-parameter curves
//!   of their surface, any analytic edge on a plane, plane sections of a
//!   cylinder). Tests compare these with closed forms to 1e-12 relative.
//! - **numeric** (`exact == false`): integrated on the exact geometry until
//!   two refinements agree to [`NUMERIC_TOLERANCE`] relative (ellipse arcs,
//!   intersection curves, general sections of cones, spheres and tori).
//!
//! # Areas and volumes
//!
//! A face is a region `R` of its surface's parameter plane, bounded by its
//! loops (unwrapped as in [`crate::uv`], pole segments included). For any
//! integrand `g(u, v)`, Green's theorem gives
//! `∬_R g du dv = ±∮ M(u, v) dv` with `M = ∫_{u₀}^{u} g(s, v) ds`
//! (the sign is the loop orientation: counter-clockwise for a face that is
//! not reversed). Pole segments have `dv = 0` and add nothing. `M` is
//! integrated in `s` by Gauss–Legendre pieces, the loop integral along each
//! co-edge by Gauss–Legendre pieces of its curve parameter. With
//! `N = P_u × P_v`:
//!
//! | Quantity | Integrand `g` |
//! |----------|---------------|
//! | area | `|N|` |
//! | first moments of area | `(P − c)·|N|` |
//! | volume (divergence theorem) | `(P − c)·N / 3` |
//! | first moments of volume | `½ (P − c)ₓ² Nₓ`, ... |
//!
//! summed over every face of a solid (void shells included: their faces face
//! into the void). `c` is a reference point near the solid, which keeps
//! rounding small.

mod distance;
mod inertia;
mod inner;
mod section;
mod thickness;
mod unbounded;

pub use distance::{
    closest, nets_within, solids_within, surface_candidates, triangle_sags, Closest, Net, Target,
};
pub use inertia::{mesh_mass_properties, principal_axes, MassProperties, MassSum};
pub use section::{area_moments, AreaMoments};
pub use thickness::{Wall, Walls};
pub use unbounded::{closest_unbounded, Unbounded};

use crate::boolean::chart::{face_halves, period_shift, EdgePoints, SEGMENTS};
use crate::brep::{BodyKind, Edge, FaceId, Solid};
use crate::bspline::{bspline_breaks, knot_crossings};
use crate::curve::Curve;
use crate::parallel::map_if;
use crate::surface::Surface;
use crate::uv::piece_segments;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

/// Relative error bound of numeric results: refinement stops when two
/// successive results agree to this.
pub const NUMERIC_TOLERANCE: f64 = 1e-9;

/// How far (relative) two refinements of a traced curve may differ when only
/// the scatter of its points is left.
const SCATTER: f64 = 1e-6;

/// A measured value and whether it is exact (see the module documentation).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured<T> {
    pub value: T,
    pub exact: bool,
}

impl<T> Measured<T> {
    fn exact(value: T) -> Self {
        Measured { value, exact: true }
    }

    fn numeric(value: T) -> Self {
        Measured {
            value,
            exact: false,
        }
    }
}

/// Gauss–Legendre nodes (positive half) and weights, 8 points on `[−1, 1]`.
const GL_X: [f64; 4] = [
    0.183_434_642_495_649_8,
    0.525_532_409_916_329,
    0.796_666_477_413_626_7,
    0.960_289_856_497_536_3,
];
const GL_W: [f64; 4] = [
    0.362_683_783_378_362,
    0.313_706_645_877_887_3,
    0.222_381_034_453_374_5,
    0.101_228_536_290_376_3,
];

/// `∫_a^b f` by 8-point Gauss–Legendre (exact for polynomials of degree 15);
/// `b < a` gives the negated integral.
fn gauss<const K: usize>(a: f64, b: f64, mut f: impl FnMut(f64) -> [f64; K]) -> [f64; K] {
    let (m, h) = (0.5 * (a + b), 0.5 * (b - a));
    let mut sum = [0.0; K];
    for i in 0..4 {
        for s in [-1.0, 1.0] {
            let v = f(m + s * h * GL_X[i]);
            for k in 0..K {
                sum[k] += GL_W[i] * v[k];
            }
        }
    }
    sum.map(|x| x * h)
}

/// `∫_a^b f` in `n` equal Gauss–Legendre pieces.
fn gauss_pieces<const K: usize>(
    a: f64,
    b: f64,
    n: usize,
    mut f: impl FnMut(f64) -> [f64; K],
) -> [f64; K] {
    let mut sum = [0.0; K];
    let h = (b - a) / n as f64;
    for i in 0..n {
        let r = gauss(a + h * i as f64, a + h * (i + 1) as f64, &mut f);
        for k in 0..K {
            sum[k] += r[k];
        }
    }
    sum
}

/// The length of `curve` between the parameters `t0` and `t1`.
pub fn curve_length(curve: &Curve, t0: f64, t1: f64) -> Measured<f64> {
    let span = (t1 - t0).abs();
    match curve {
        Curve::Line(l) => Measured::exact(span * l.dir.length()),
        Curve::Circle(c) => Measured::exact(span * c.radius),
        Curve::Ellipse(_) => {
            // The speed is smooth: Gauss pieces converge very fast.
            let len = |n: usize| gauss_pieces(t0, t1, n, |t| [curve.d1(t).length()])[0].abs();
            let mut n = ((16.0 * span / TAU).ceil() as usize).max(2);
            let mut prev = len(n);
            loop {
                n *= 2;
                let cur = len(n);
                if (cur - prev).abs() <= NUMERIC_TOLERANCE * 1e-3 * cur || n > 1 << 14 {
                    return Measured::numeric(cur);
                }
                prev = cur;
            }
        }
        Curve::Intersection(_) => {
            // Chords of refined points, extrapolated (the chord error is
            // quadratic in the step). A finer step keeps the points of the
            // one before.
            let at = |i: usize, n: usize| curve.eval(t0 + (t1 - t0) * i as f64 / n as f64);
            let chords = |p: &[DVec3]| -> f64 { p.windows(2).map(|w| w[0].distance(w[1])).sum() };
            let mut n = 64;
            let mut points: Vec<DVec3> = (0..=n).map(|i| at(i, n)).collect();
            let mut coarse = chords(&points);
            let mut prev = f64::INFINITY;
            let mut last_change = f64::INFINITY;
            loop {
                n *= 2;
                points = (0..=n)
                    .map(|i| if i % 2 == 0 { points[i / 2] } else { at(i, n) })
                    .collect();
                let fine = chords(&points);
                let r = (4.0 * fine - coarse) / 3.0;
                let change = (r - prev).abs();
                // Each halving takes a smooth error down many times. Where
                // it no longer does, what is left is the scatter of the
                // points themselves, and finer steps only add it up.
                let scatter = change > 0.5 * last_change && change <= SCATTER * r.max(1.0);
                if change <= NUMERIC_TOLERANCE * r.max(1.0) || scatter || n >= 1 << 14 {
                    return Measured::numeric(r);
                }
                prev = r;
                last_change = change;
                coarse = fine;
            }
        }
        // Adaptive Gauss–Legendre on the 2D curve (lengths are kept by
        // the rigid placement).
        Curve::Spline(s) => {
            let (a, b) = (t0.min(t1), t0.max(t1));
            Measured::numeric(s.curve.length_between(a, b, NUMERIC_TOLERANCE * 1e-3))
        }
        Curve::Bspline(s) => {
            let (a, b) = (t0.min(t1), t0.max(t1));
            Measured::numeric(s.length_between(a, b, NUMERIC_TOLERANCE * 1e-3))
        }
    }
}

/// The length of an edge.
pub fn edge_length(e: &Edge) -> Measured<f64> {
    curve_length(&e.curve, e.t0, e.t1)
}

/// Area, centre of area and perimeter of a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceProperties {
    pub area: f64,
    pub centroid: DVec3,
    /// Total length of the boundary edges (seams are not boundary).
    pub perimeter: f64,
    /// The area and centre of area are exact.
    pub exact: bool,
    /// The perimeter is exact.
    pub perimeter_exact: bool,
}

/// Volume, surface area and centre of gravity of a solid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolidProperties {
    pub volume: f64,
    /// The outer skin's area: the faces of the lumps' outer shells, the
    /// area a body is measured by (finding CO-3).
    pub area: f64,
    /// The area of the faces bounding closed voids inside the material
    /// (the lumps' other shells); 0 without voids.
    pub cavity_area: f64,
    /// The centre of gravity of a homogeneous solid.
    pub centroid: DVec3,
    pub exact: bool,
}

/// Area, centre of area and boundary length of a sheet (or of any body's
/// faces): what a body without volume has instead of [`SolidProperties`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetProperties {
    pub area: f64,
    pub centroid: DVec3,
    /// Total length of the free edges (the sheet's boundary; 0 for a closed
    /// sheet).
    pub boundary_length: f64,
    /// The area and centre of area are exact.
    pub exact: bool,
}

/// The number of integrated quantities per face ([`Moments`]).
const NM: usize = 14;

/// The integrated quantities of one face: area, first moments of area,
/// volume share, first moments of volume, second moments of volume
/// (`∫x²`, `∫y²`, `∫z²`, `∫xy`, `∫yz`, `∫zx` over the volume, by the
/// divergence theorem: Measure Inertia).
type Moments = [f64; NM];

fn integrand(s: &Surface, uv: DVec2, c: DVec3) -> Moments {
    let [p, pu, pv] = match s {
        Surface::Bspline(b) => b.ders(uv),
        _ => {
            let [pu, pv] = s.d1(uv);
            [s.eval(uv), pu, pv]
        }
    };
    let q = p - c;
    let n = pu.cross(pv);
    let j = n.length();
    [
        j,
        q.x * j,
        q.y * j,
        q.z * j,
        q.dot(n) / 3.0,
        0.5 * q.x * q.x * n.x,
        0.5 * q.y * q.y * n.y,
        0.5 * q.z * q.z * n.z,
        q.x * q.x * q.x / 3.0 * n.x,
        q.y * q.y * q.y / 3.0 * n.y,
        q.z * q.z * q.z / 3.0 * n.z,
        0.5 * q.x * q.x * q.y * n.x,
        0.5 * q.y * q.y * q.z * n.y,
        0.5 * q.z * q.z * q.x * n.z,
    ]
}

/// `M(u, v) = ∫_{u0}^{u} g(s, v) ds`; `inner` are the ends of the pieces along
/// an extrusion ([`inner::extrusion_breaks`]), empty on any other surface.
fn antiderivative(s: &Surface, u0: f64, uv: DVec2, c: DVec3, inner: &[f64]) -> Moments {
    // On a plane `g` is a polynomial of degree 2 in `u`: one piece is exact.
    // On periodic surfaces it is a trigonometric polynomial of low degree:
    // pieces of at most π/8 integrate it to rounding error.
    // On an extrusion the flux is a polynomial of `u` between the curve's
    // knots, the area is not: the pieces are found for the face beforehand.
    let breaks = match s {
        Surface::Extrusion(_) => Some(inner::within(inner, u0.min(uv.x), u0.max(uv.x))),
        // Rational in `u` between the knots: four Gauss pieces per span.
        Surface::Sweep(x) => Some(
            x.breaks_in(u0.min(uv.x), u0.max(uv.x))
                .windows(2)
                .flat_map(|w| (0..4).map(move |k| w[0] + (w[1] - w[0]) * k as f64 / 4.0))
                .chain(std::iter::once(u0.max(uv.x)))
                .collect::<Vec<f64>>(),
        ),
        // Polynomial (or rational) in `u` between the knots, but `|N|` is a
        // square root: two Gauss pieces per span or more.
        Surface::Bspline(b) => Some(bspline_pieces(b, 0, u0.min(uv.x), u0.max(uv.x))),
        _ => None,
    };
    if let Some(br) = breaks {
        let mut sum: Moments = [0.0; NM];
        for w in br.windows(2) {
            let r = gauss(w[0], w[1], |u| integrand(s, DVec2::new(u, uv.y), c));
            for k in 0..NM {
                sum[k] += r[k];
            }
        }
        return if uv.x < u0 { sum.map(|m| -m) } else { sum };
    }
    let n = match s {
        Surface::Plane(_) => 1,
        _ => (((uv.x - u0).abs() / (PI / 8.0)).ceil() as usize).max(1),
    };
    gauss_pieces(u0, uv.x, n, |u| integrand(s, DVec2::new(u, uv.y), c))
}

/// `L(u, v) = ∫_{v0}^{v} g(u, t) dt`, for a free-form or swept face whose
/// inner integral runs along `v` (see [`FacePlan`]).
fn antiderivative_v(s: &Surface, v0: f64, uv: DVec2, c: DVec3) -> Moments {
    let (lo, hi) = (v0.min(uv.y), v0.max(uv.y));
    let br = match s {
        Surface::Bspline(b) => bspline_pieces(b, 1, lo, hi),
        _ => sweep_v_breaks(lo, hi),
    };
    let mut sum: Moments = [0.0; NM];
    for w in br.windows(2) {
        let r = gauss(w[0], w[1], |v| integrand(s, DVec2::new(uv.x, v), c));
        for k in 0..NM {
            sum[k] += r[k];
        }
    }
    if uv.y < v0 {
        sum.map(|m| -m)
    } else {
        sum
    }
}

/// Pieces across a swept face (`v` in `[0, 1]`), graded towards both rows
/// as in [`sweep_rectangle`], within `[lo, hi]`.
fn sweep_v_breaks(lo: f64, hi: f64) -> Vec<f64> {
    let mut vs: Vec<f64> = (1..=6i32).map(|k| 0.5f64.powi(2 * k - 1)).collect();
    vs.extend(vs.clone().iter().map(|v| 1.0 - v));
    vs.retain(|&v| v > lo && v < hi);
    vs.extend([lo, hi]);
    vs.sort_by(f64::total_cmp);
    vs.dedup();
    vs
}

/// The pieces the inner integral of `b` runs over along `dir`: two per knot
/// span, and more towards the ends of a span whose weights differ much. The
/// denominator of a sharp conic section (weights 1, w, 1) has its zeros
/// `1 / 2w` beyond the ends, too near for one piece to see past.
fn bspline_pieces(b: &crate::bspline::BsplineSurface, dir: usize, lo: f64, hi: f64) -> Vec<f64> {
    let breaks = bspline_breaks(b, dir, lo, hi, 1);
    let ratio = if b.is_rational() {
        let [nu, nv] = b.count();
        let (n, step) = if dir == 0 { (nu, nv) } else { (nv, 1) };
        let (least, most) = (0..n)
            .map(|i| b.weight(i * step))
            .fold((f64::MAX, 0.0f64), |(a, z), w| (a.min(w), z.max(w)));
        most / least
    } else {
        1.0
    };
    let halvings = 1 + (2.0 * ratio.log2()).clamp(0.0, 12.0) as i32;
    let mut out = vec![lo];
    for w in breaks.windows(2) {
        let span = w[1] - w[0];
        out.extend((1..=halvings).rev().map(|k| w[0] + span * 0.5f64.powi(k)));
        out.extend((2..=halvings).map(|k| w[1] - span * 0.5f64.powi(k)));
        out.push(w[1]);
    }
    out
}

/// The curve parameters of the points `chart::sample` gives for an edge.
fn sample_params(e: &Edge) -> Vec<f64> {
    let mut ts = vec![e.t0];
    match &e.curve {
        Curve::Line(_) => {}
        Curve::Intersection(m) => ts.extend(m.sample_params(e.t0, e.t1, SEGMENTS)),
        Curve::Spline(s) => {
            let p = s.sample_params(e.t0, e.t1, SEGMENTS);
            ts.extend_from_slice(&p[1..p.len() - 1]);
        }
        Curve::Bspline(s) => {
            let p = crate::sweep::sample_params(s, e.t0, e.t1, SEGMENTS);
            ts.extend_from_slice(&p[1..p.len() - 1]);
        }
        _ => {
            let span = e.t1 - e.t0;
            let k = piece_segments(span, SEGMENTS);
            ts.extend((1..k).map(|i| e.t0 + span * i as f64 / k as f64));
        }
    }
    ts.push(e.t1);
    ts
}

/// Whether the loop integrand along this co-edge is a polynomial or
/// trigonometric polynomial of its parameter (see the module notes).
fn quadrature_exact(s: &Surface, curve: &Curve, uv: &[DVec2]) -> bool {
    // Marched and fitted curves, and the rational swept and free-form
    // faces, are integrated numerically.
    if matches!(curve, Curve::Intersection(_) | Curve::Bspline(_))
        || matches!(s, Surface::Sweep(_) | Surface::Bspline(_))
    {
        return false;
    }
    if matches!(s, Surface::Plane(_)) {
        return true;
    }
    if matches!(s, Surface::Cylinder(_)) {
        // Lines along the axis, circles across it, ellipses of plane cuts:
        // `u` is affine in the curve parameter and `v` trigonometric.
        return true;
    }
    let (lo, hi) = uv.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    );
    let d = hi - lo;
    d.x <= 1e-12 || d.y <= 1e-12
}

/// Is face `f` integrated numerically whatever its place in the parameter
/// plane: a swept or free-form face, or one with a marched or fitted edge?
/// Known without the plan of its integrals ([`FacePlan`]), which takes up to
/// a second on such a face.
fn is_numeric(solid: &Solid, f: FaceId) -> bool {
    let Some(face) = solid.faces.get(f) else {
        return true;
    };
    let mut edges = face.loops.iter().flatten().map(|ce| &solid.edges[ce.edge]);
    matches!(face.surface, Surface::Sweep(_) | Surface::Bspline(_))
        || edges.any(|e| matches!(e.curve, Curve::Intersection(_) | Curve::Bspline(_)))
}

/// The moments of face `f` about `c`, and whether they are exact. Numeric
/// faces are integrated again with every piece split in two until two
/// results agree to [`NUMERIC_TOLERANCE`].
fn face_moments(solid: &Solid, f: FaceId, c: DVec3) -> Option<(Moments, bool)> {
    let plan = FacePlan::new(solid, f)?;
    let (mut prev, exact) = plan.moments(solid, f, c, 1)?;
    if exact {
        return Some((prev, true));
    }
    let size = {
        let pts = face_points(solid, f);
        let lo = pts
            .iter()
            .fold(DVec3::splat(f64::INFINITY), |a, &p| a.min(p));
        let hi = pts
            .iter()
            .fold(DVec3::splat(f64::NEG_INFINITY), |a, &p| a.max(p));
        (hi - lo).length().max((c - lo).length()).max(1e-9)
    };
    let mut pieces = 2;
    loop {
        let (cur, _) = plan.moments(solid, f, c, pieces)?;
        let area = cur[0].abs().max(prev[0].abs());
        let s2 = size * size;
        let s3 = s2 * size;
        let scale = [
            1.0, size, size, size, size, s2, s2, s2, s3, s3, s3, s3, s3, s3,
        ];
        let agree =
            (0..NM).all(|k| (cur[k] - prev[k]).abs() <= NUMERIC_TOLERANCE * 1e-1 * area * scale[k]);
        if agree || pieces >= 16 {
            return Some((cur, false));
        }
        prev = cur;
        pieces *= 2;
    }
}

/// [`face_moments`] with every quadrature piece split into `pieces`.
fn face_moments_with(solid: &Solid, f: FaceId, c: DVec3, pieces: usize) -> Option<(Moments, bool)> {
    FacePlan::new(solid, f)?.moments(solid, f, c, pieces)
}

/// What the loop integral of a face needs at every refinement, found once
/// per face: its loops in the parameter plane, `u₀`, and for every co-edge
/// its sample parameters and the segments between them with their cuts
/// (the knot crossings of a free-form face, each a bisection of
/// projections, which do not depend on the number of pieces).
struct FacePlan {
    halves: Vec<Vec<crate::boolean::chart::UvHalf>>,
    /// The direction the inner integral runs along (0: `M = ∫ g du`, the
    /// loop integral `∮ M dv`; 1: `L = ∫ g dv`, `−∮ L du`), and where it
    /// starts (the least `u`, or `v`, of the loops). Along `v` for a
    /// free-form face with fewer knot lines across `v` within the face:
    /// every point of the loop integral integrates across all knot spans
    /// of that direction, so a surface dense along `u` (the fitted offset
    /// of a fillet along a long chain, some 2000 rows) would cost the
    /// square of its rows.
    dir: usize,
    u0: f64,
    /// The ends of the pieces the inner integral runs over on an extrusion.
    inner: Vec<f64>,
    /// Per half of `halves` (flattened), its co-edges' segments; `None`
    /// for a half that adds nothing (a pole segment, a row of a swept
    /// face). `None` in all when the samples of an edge do not match it
    /// (an invalid solid).
    edges: Option<Vec<Option<EdgePlan>>>,
}

struct EdgePlan {
    /// Sample parameters of the edge, in the co-edge's direction.
    ts: Vec<f64>,
    /// Segments `(g, hi, cuts)`: from sample `g` to sample `hi`, cut at
    /// `cuts` (both ends included).
    segments: Vec<(usize, usize, Vec<f64>)>,
    exact: bool,
}

impl FacePlan {
    fn new(solid: &Solid, f: FaceId) -> Option<FacePlan> {
        let face = solid.faces.get(f)?;
        let s = &face.surface;
        let of_loops = face.loops.iter().flatten().map(|ce| ce.edge);
        let points = EdgePoints::plain(&solid.vertices, &solid.edges, of_loops);
        let halves = face_halves(&points, &solid.edges, s, face.reversed, &face.loops).ok()?;
        let (lo, hi) = halves.iter().flatten().flat_map(|h| h.uv.iter()).fold(
            (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
            |(lo, hi), &q| (lo.min(q), hi.max(q)),
        );
        if !lo.is_finite() {
            return None;
        }
        // The cost of one inner integral (Gauss pieces) per direction.
        let dir = match s {
            // A pole segment runs along `u` at the pole's `v`: it adds
            // nothing integrated along `u` (`dv = 0`), but along `v` it
            // would carry the integral across the whole face.
            Surface::Bspline(_) if !s.poles().is_empty() => 0,
            Surface::Bspline(b) => {
                let pieces = |d: usize| bspline_breaks(b, d, lo[d], hi[d], 1).len();
                usize::from(pieces(1) < pieces(0))
            }
            Surface::Sweep(x) => {
                let along = 4 * x.breaks_in(lo.x, hi.x).len().saturating_sub(1);
                usize::from(sweep_v_breaks(lo.y, hi.y).len() - 1 < along)
            }
            _ => 0,
        };
        let u0 = lo[dir];
        let inner = match s {
            Surface::Extrusion(x) => inner::extrusion_breaks(x, lo.x, hi.x),
            _ => Vec::new(),
        };
        let flat: Vec<_> = halves.iter().flatten().collect();
        let long = matches!(s, Surface::Bspline(_)) && flat.iter().any(|h| h.uv.len() > 64);
        let edges = map_if(long, flat.len(), |k| Self::edge(solid, s, dir, flat[k]))
            .into_iter()
            .collect();
        Some(FacePlan {
            halves,
            dir,
            u0,
            inner,
            edges,
        })
    }

    /// The plan of one half; `Some(None)` when it adds nothing, `None` when
    /// its samples do not match the edge (an invalid solid).
    fn edge(
        solid: &Solid,
        s: &Surface,
        dir: usize,
        half: &crate::boolean::chart::UvHalf,
    ) -> Option<Option<EdgePlan>> {
        let Some(ce) = half.ce else {
            // A pole segment: dv = 0 (faces with poles are integrated
            // along `u`).
            return Some(None);
        };
        // Along a row of a swept face `v` is constant (`dv = 0`); integrated
        // along `v`, a face's edges across it keep `u` (`du = 0`).
        let across = 1 - dir;
        if dir == 1 || matches!(s, Surface::Sweep(_)) {
            let (lo, hi) = half
                .uv
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), q| {
                    (lo.min(q[across]), hi.max(q[across]))
                });
            if hi - lo <= 1e-9 {
                return Some(None);
            }
        }
        let e = &solid.edges[ce.edge];
        let mut ts = sample_params(e);
        if ts.len() != half.uv.len() {
            return None;
        }
        if ce.reversed {
            ts.reverse();
        }
        let exact = quadrature_exact(s, &e.curve, &half.uv);
        let marched = matches!(e.curve, Curve::Intersection(_));
        // A marched curve's parametrisation is smooth only between its
        // skeleton points (every one is a sample), a spline's between its
        // knots (all samples too): one piece per sample.
        let piecewise = marched || matches!(e.curve, Curve::Spline(_) | Curve::Bspline(_));
        let step = if matches!(e.curve, Curve::Line(_)) || piecewise {
            1
        } else {
            8
        };
        let n = ts.len();
        let mut segments = Vec::new();
        let mut g = 0;
        while g + 1 < n {
            let hi = (g + step).min(n - 1);
            let (ta, tb) = (ts[g], ts[hi]);
            // Where the edge crosses a knot line of a free-form face, the
            // parameters along it have a corner (the knot may be only C0 in
            // the parametrisation though the surface is smooth): Gauss pieces
            // would converge slowly across it. Split the segment there.
            let mut cuts = vec![ta];
            if let Surface::Bspline(b) = s {
                let near = |t: f64| nearest_sample(&ts, g, hi, t);
                cuts.extend(knot_crossings(b, ta, tb, half.uv[g], half.uv[hi], |t| {
                    uv_near(s, e.curve.eval(t), half.uv[near(t)])
                }));
            }
            cuts.push(tb);
            segments.push((g, hi, cuts));
            g = hi;
        }
        Some(Some(EdgePlan {
            ts,
            segments,
            exact,
        }))
    }

    /// The moments about `c` with every quadrature piece split into
    /// `pieces`, and whether they are exact.
    fn moments(
        &self,
        solid: &Solid,
        f: FaceId,
        c: DVec3,
        pieces: usize,
    ) -> Option<(Moments, bool)> {
        let face = &solid.faces[f];
        let s = &face.surface;
        if let Surface::Sweep(x) = s {
            if let Some(sum) = sweep_rectangle(s, x, &self.halves, face.reversed, c, pieces) {
                return Some((sum, false));
            }
        }
        let mut exact = true;
        let mut work = Vec::new();
        for (half, plan) in self.halves.iter().flatten().zip(self.edges.as_ref()?) {
            let (Some(plan), Some(ce)) = (plan, half.ce) else {
                continue;
            };
            exact &= plan.exact;
            let curve = &solid.edges[ce.edge].curve;
            work.extend(plan.segments.iter().map(|x| (half, plan, curve, x)));
        }
        // Summed run by run in their order, so that the result does not
        // depend on the number of threads.
        const RUN: usize = 8;
        let runs: Vec<_> = work.chunks(RUN).collect();
        let parts = map_if(runs.len() > 8, runs.len(), |k| {
            let mut sum: Moments = [0.0; NM];
            for (half, plan, curve, segment) in runs[k] {
                let part = self.segment(s, c, pieces, half, plan, curve, segment);
                for k in 0..NM {
                    sum[k] += part[k];
                }
            }
            sum
        });
        let mut sum: Moments = [0.0; NM];
        for part in parts {
            for k in 0..NM {
                sum[k] += part[k];
            }
        }
        // Loops run counter-clockwise in the parameter plane when the face is not
        // reversed. The flux terms already carry the orientation of `N`.
        let sign = if face.reversed { -1.0 } else { 1.0 };
        for v in sum.iter_mut().take(4) {
            *v *= sign;
        }
        Some((sum, exact))
    }

    /// The part of the loop integral along one segment of an edge.
    #[allow(clippy::too_many_arguments)]
    fn segment(
        &self,
        s: &Surface,
        c: DVec3,
        pieces: usize,
        half: &crate::boolean::chart::UvHalf,
        plan: &EdgePlan,
        curve: &Curve,
        (g, hi, cuts): &(usize, usize, Vec<f64>),
    ) -> Moments {
        let mut r = [0.0; NM];
        for w in cuts.windows(2) {
            let part = gauss_pieces(w[0], w[1], pieces, |t| {
                let j = nearest_sample(&plan.ts, *g, *hi, t);
                let (p, tangent) = match curve {
                    Curve::Intersection(m) => m.eval_d1(t),
                    curve => (curve.eval(t), curve.d1(t)),
                };
                let uv = uv_near(s, p, half.uv[j]);
                // dv/dt (du/dt) of the tangent written as du·pu + dv·pv
                // (the parameter lines need not be orthogonal: swept faces).
                let [pu, pv] = s.d1(uv);
                let (uu, uv_, vv) = (pu.dot(pu), pu.dot(pv), pv.dot(pv));
                let det = uu * vv - uv_ * uv_;
                let solve = det > 1e-12 * uu * vv;
                if self.dir == 1 {
                    let du = if solve {
                        (vv * pu.dot(tangent) - uv_ * pv.dot(tangent)) / det
                    } else {
                        pu.dot(tangent) / uu
                    };
                    antiderivative_v(s, self.u0, uv, c).map(|m| -m * du)
                } else {
                    let dv = if solve {
                        (uu * pv.dot(tangent) - uv_ * pu.dot(tangent)) / det
                    } else {
                        pv.dot(tangent) / vv
                    };
                    antiderivative(s, self.u0, uv, c, &self.inner).map(|m| m * dv)
                }
            });
            for k in 0..NM {
                r[k] += part[k];
            }
        }
        r
    }
}

/// The sample of `ts[g..=hi]` nearest to `t`.
fn nearest_sample(ts: &[f64], g: usize, hi: usize, t: f64) -> usize {
    (g..=hi)
        .min_by(|&a, &b| (ts[a] - t).abs().total_cmp(&(ts[b] - t).abs()))
        .unwrap_or(g)
}

/// The face parameters of the boundary point `p` (on a side of the face's
/// parameter rectangle when it lies on one), in the period of the sample
/// parameters `near`.
fn uv_near(s: &Surface, p: DVec3, near: DVec2) -> DVec2 {
    let raw = crate::boolean::chart::face_uv_near(s, p, near);
    raw + period_shift(s, raw, near)
}

/// The moments of a swept face trimmed by its whole parameter rectangle
/// (one loop: both rows and the seam twice, as every fillet face along a
/// closed chain is): `∬ g du dv` directly, Gauss pieces per knot span in
/// `u` (each split into `pieces`) and `pieces` in `v`. Much cheaper than the
/// loop integral, whose seam points each integrate across the whole period.
/// `None` for any other trim.
fn sweep_rectangle(
    s: &Surface,
    x: &crate::sweep::SweepSurface,
    halves: &[Vec<crate::boolean::chart::UvHalf>],
    reversed: bool,
    c: DVec3,
    pieces: usize,
) -> Option<Moments> {
    if halves.len() != 1 {
        return None;
    }
    let pts: Vec<DVec2> = halves[0]
        .iter()
        .flat_map(|h| h.uv.iter().copied())
        .collect();
    if pts.len() < 4 {
        return None;
    }
    let (lo, hi) = pts.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    );
    let period = x.period();
    let rect = period;
    let area = 0.5
        * (0..pts.len())
            .map(|i| pts[i].perp_dot(pts[(i + 1) % pts.len()]))
            .sum::<f64>();
    let full = (hi.x - lo.x - period).abs() <= 1e-9 * period.max(1.0)
        && lo.y.abs() <= 1e-9
        && (hi.y - 1.0).abs() <= 1e-9
        && (area.abs() - rect).abs() <= 1e-9 * rect;
    if !full {
        return None;
    }
    if let Some(r) = x.revolved() {
        return Some(turned_arc(r, area.signum(), reversed, c));
    }
    // Across, pieces graded towards both rows: where a row runs along a
    // blade edge the surface narrows there and `|N|` changes fast.
    let mut vs: Vec<f64> = (1..=6i32).map(|k| 0.5f64.powi(2 * k - 1)).collect();
    vs.extend(vs.clone().iter().map(|v| 1.0 - v));
    vs.extend([0.0, 1.0]);
    vs.sort_by(f64::total_cmp);
    vs.dedup();
    let mut sum: Moments = [0.0; NM];
    for w in x.breaks_in(0.0, period).windows(2) {
        let r = gauss_pieces(w[0], w[1], pieces, |u| {
            let mut acc = [0.0; NM];
            for b in vs.windows(2) {
                let r = gauss_pieces(b[0], b[1], pieces, |v| integrand(s, DVec2::new(u, v), c));
                for k in 0..NM {
                    acc[k] += r[k];
                }
            }
            acc
        });
        for k in 0..NM {
            sum[k] += r[k];
        }
    }
    // As the loop integral: counter-clockwise loops give `∬ g`; area terms
    // are then made positive by the face's sense, flux terms keep it.
    let o = area.signum();
    for v in sum.iter_mut().skip(4) {
        *v *= o;
    }
    let sign = if reversed { -1.0 } else { 1.0 };
    for v in sum.iter_mut().take(4) {
        *v *= o * sign;
    }
    Some(sum)
}

/// The moments of a whole swept face that is an arc turned about an axis,
/// on its closed form (trigonometric polynomials of low degree both ways:
/// exact to rounding on pieces of at most π/8). `turn` is the sense of the
/// face's loop in the sweep's parameter plane.
fn turned_arc(r: &crate::revolved_sweep::Revolved, turn: f64, reversed: bool, c: DVec3) -> Moments {
    let s = Surface::Torus(r.torus);
    let [v0, v1] = [r.tube[0].min(r.tube[1]), r.tube[0].max(r.tube[1])];
    let across = (((v1 - v0) / (PI / 8.0)).ceil() as usize).max(1);
    // As `sweep_rectangle`: the sweep's normal gives the flux its sign, the
    // face's sense makes the area positive.
    let flux = if r.outward { turn } else { -turn };
    let area = if reversed { -turn } else { turn };
    let sum = gauss_pieces(0.0, 2.0 * PI, 16, |u| {
        gauss_pieces(v0, v1, across, |v| integrand(&s, DVec2::new(u, v), c))
    });
    std::array::from_fn(|k| sum[k] * if k < 4 { area } else { flux })
}

/// A point near the geometry, to measure moments about.
fn reference(points: impl Iterator<Item = DVec3>) -> DVec3 {
    let (lo, hi) = points.fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    );
    if lo.is_finite() && hi.is_finite() {
        0.5 * (lo + hi)
    } else {
        DVec3::ZERO
    }
}

/// The vertices of a face's loops, and its surface's origin (a face without
/// vertices, a full sphere, still gets a nearby point).
fn face_points(solid: &Solid, f: FaceId) -> Vec<DVec3> {
    let face = &solid.faces[f];
    let mut pts: Vec<DVec3> = face
        .loops
        .iter()
        .flatten()
        .flat_map(|ce| {
            let e = &solid.edges[ce.edge];
            [solid.vertices[e.start], e.eval(0.5 * (e.t0 + e.t1))]
        })
        .collect();
    if pts.is_empty() {
        pts.push(face.surface.eval(DVec2::ZERO));
    }
    pts
}

/// Area, centre of area and perimeter of face `f`. `None` for a face that
/// cannot be mapped to its parameter plane (an invalid solid).
pub fn face_properties(solid: &Solid, f: FaceId) -> Option<FaceProperties> {
    let c = reference(face_points(solid, f).into_iter());
    let (m, exact) = face_moments(solid, f, c)?;
    let mut perimeter = 0.0;
    let mut perimeter_exact = true;
    for ce in solid.faces[f].loops.iter().flatten() {
        let e = &solid.edges[ce.edge];
        if !e.seam {
            let l = edge_length(e);
            perimeter += l.value;
            perimeter_exact &= l.exact;
        }
    }
    let area = m[0];
    Some(FaceProperties {
        area,
        centroid: c + DVec3::new(m[1], m[2], m[3]) / area,
        perimeter,
        exact,
        perimeter_exact,
    })
}

/// Area and centre of area of face `f` when one quadrature pass gives them
/// exactly (planes, and cylinders, cones and spheres bounded by lines and
/// circles): a fraction of a millisecond. `None` for every other face, whose
/// numeric integration ([`face_properties`]) can take seconds on a B-spline or
/// torus face bounded by intersection curves. Perimeter is left 0 (not
/// computed).
pub fn face_area_if_exact(solid: &Solid, f: FaceId) -> Option<FaceProperties> {
    if is_numeric(solid, f) {
        return None;
    }
    let c = reference(face_points(solid, f).into_iter());
    let (m, exact) = face_moments_with(solid, f, c, 1)?;
    exact.then(|| FaceProperties {
        area: m[0],
        centroid: c + DVec3::new(m[1], m[2], m[3]) / m[0],
        perimeter: 0.0,
        exact: true,
        perimeter_exact: false,
    })
}

/// Volume, surface area and centre of gravity of a solid. `None` when a
/// face cannot be mapped to its parameter plane (an invalid solid), and for
/// every body that is not a solid ([`Solid::kind`]): a sheet, wire or point
/// body has no volume (use [`sheet_properties`] for a sheet's area).
pub fn solid_properties(solid: &Solid) -> Option<SolidProperties> {
    solid_totals(solid).map(|t| t.properties())
}

/// Volume, outer surface area, centre of gravity and the second moments of
/// the volume about the centre of gravity of a solid: what Measure Inertia
/// reads (docs/design/materials.md). Exact where [`solid_properties`] is
/// (the integrands are polynomials of one degree more). `None` as for
/// [`solid_properties`].
pub fn solid_mass_properties(solid: &Solid) -> Option<MassProperties> {
    solid_totals(solid).map(|t| t.mass_properties())
}

/// [`solid_properties`] and [`solid_mass_properties`] at the cost of one:
/// both come from the same integrals.
pub fn solid_measures(solid: &Solid) -> Option<(SolidProperties, MassProperties)> {
    solid_totals(solid).map(|t| (t.properties(), t.mass_properties()))
}

/// The moments of every face of a solid summed about a point near it.
struct Totals {
    c: DVec3,
    moments: Moments,
    cavity_area: f64,
    exact: bool,
}

impl Totals {
    fn properties(&self) -> SolidProperties {
        SolidProperties {
            volume: self.moments[4],
            area: self.moments[0] - self.cavity_area,
            cavity_area: self.cavity_area,
            centroid: self.centroid(),
            exact: self.exact,
        }
    }

    fn mass_properties(&self) -> MassProperties {
        let m = &self.moments;
        let volume = m[4];
        // Second moments about the reference point, then moved to the centre
        // of gravity (parallel axis theorem).
        let about_c = glam::DMat3::from_cols(
            DVec3::new(m[8], m[11], m[13]),
            DVec3::new(m[11], m[9], m[12]),
            DVec3::new(m[13], m[12], m[10]),
        );
        let g = DVec3::new(m[5], m[6], m[7]) / volume;
        let shift = glam::DMat3::from_cols(g * g.x, g * g.y, g * g.z) * volume;
        MassProperties {
            volume,
            area: m[0] - self.cavity_area,
            centroid: self.c + g,
            second: about_c - shift,
            exact: self.exact,
        }
    }

    fn centroid(&self) -> DVec3 {
        self.c + DVec3::new(self.moments[5], self.moments[6], self.moments[7]) / self.moments[4]
    }
}

fn solid_totals(solid: &Solid) -> Option<Totals> {
    if solid.kind() != Some(BodyKind::Solid) {
        return None;
    }
    let c = reference((0..solid.faces.len()).flat_map(|f| face_points(solid, f).into_iter()));
    let mut total: Moments = [0.0; NM];
    let mut exact = true;
    let mut cavity = vec![false; solid.faces.len()];
    for lump in &solid.lumps {
        for &sh in lump.shells.iter().skip(1) {
            for &f in solid.shells.get(sh).map_or(&[][..], |s| &s.faces[..]) {
                if let Some(c) = cavity.get_mut(f) {
                    *c = true;
                }
            }
        }
    }
    let mut cavity_area = 0.0;
    // A free-form or marched boundary takes a face a second; the faces of a
    // block together take less than starting a thread.
    let slow = solid.faces.len() > 1
        && ((solid.faces.iter())
            .any(|f| matches!(f.surface, Surface::Bspline(_) | Surface::Sweep(_)))
            || (solid.edges.iter())
                .any(|e| matches!(e.curve, Curve::Intersection(_) | Curve::Bspline(_))));
    let faces = map_if(slow, solid.faces.len(), |f| face_moments(solid, f, c));
    for (f, moments) in faces.into_iter().enumerate() {
        let (m, e) = moments?;
        for k in 0..NM {
            total[k] += m[k];
        }
        if cavity[f] {
            cavity_area += m[0];
        }
        exact &= e;
    }
    Some(Totals {
        c,
        moments: total,
        cavity_area,
        exact,
    })
}

/// Area, centre of area and boundary length of the faces of a body: a
/// sheet's, or a solid's surface. `None` for a body without faces (a wire or
/// point body) and when a face cannot be mapped to its parameter plane (an
/// invalid body).
pub fn sheet_properties(body: &Solid) -> Option<SheetProperties> {
    if body.faces.is_empty() {
        return None;
    }
    let c = reference((0..body.faces.len()).flat_map(|f| face_points(body, f).into_iter()));
    let mut total = [0.0; 4];
    let mut exact = true;
    for f in 0..body.faces.len() {
        let (m, e) = face_moments(body, f, c)?;
        for k in 0..4 {
            total[k] += m[k];
        }
        exact &= e;
    }
    let boundary_length = body
        .free_edges()
        .into_iter()
        .map(|e| edge_length(&body.edges[e]).value)
        .sum();
    Some(SheetProperties {
        area: total[0],
        centroid: c + DVec3::new(total[1], total[2], total[3]) / total[0],
        boundary_length,
        exact,
    })
}

#[cfg(test)]
mod tests;
