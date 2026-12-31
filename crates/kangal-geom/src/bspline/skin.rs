// SPDX-License-Identifier: AGPL-3.0-or-later
//! Skinning (lofting) through sections and the bilinear Coons patch
//! (docs/design/surface-fitting.md §4).
//!
//! **Skinning.** A [`Section`] is a chain of B-spline curves (lines, arcs
//! and conics converted exactly, rational where needed; splines as they
//! are), open or closed. The sections are coupled ([`Coupling`]), joined
//! into one curve each over `[0, 1]`, made compatible (one degree, one knot
//! vector) and every column of homogeneous control points is interpolated
//! across the sections. The surface's `u` runs along the sections, its `v`
//! across them; it passes exactly through every section (`v` of section
//! `k` is [`Skin::sections`]`[k]`).
//!
//! - **Coupling.** The coupling points of a section are where its curves
//!   meet: [`Coupling::Ratio`] uses none (the sections are coupled by the
//!   ratio of their arc length, curve by curve), [`Coupling::Tangency`]
//!   the points where the tangent breaks, [`Coupling::Vertex`] every point
//!   where two curves meet; [`Coupling::Curvature`] pairs corners and jumps of
//!   bend (`skin/pairing.rs`). Every section must have as many coupling points
//!   (`CouplingCount` otherwise; pairs always have); the `j`-th of every section goes to one
//!   common parameter (the mean of their arc length ratios), so corners
//!   couple to corners. Between coupling points the curves are spread by
//!   arc length.
//! - **Closed sections** start at their closing point (by default where the
//!   first curve starts; any point on the section, the curve is split
//!   there) and run in their direction ([`Section::with_reversed`] turns
//!   it). The skin is then closed in `u`: its first and last control
//!   columns coincide.
//! - **Ends.** [`EndCondition::Direction`] makes the skin leave the first
//!   section (or reach the last one) along a given direction, for example
//!   square to the section's plane.
//!
//! **Coons patch.** [`coons`] fills four boundary curves meeting at their
//! corners with `S = R_u + R_v − B` (two ruled surfaces less the bilinear
//! patch of the corners), exact in the spline spaces of the boundaries.

mod held;
mod pairing;

use super::compat::{join_chain, make_compatible};
use super::fit::Parametrization;
use super::fit_surf::{averaged_params, fit_grid, interpolate_hom, surface_from};
use super::space::{KnotSpace, Projector};
use super::{Bspline, BsplineCurve, BsplineError, BsplineSurface};
use crate::curve::Curve;
use crate::tol;
use glam::DVec3;

/// Where the curves of a section must meet, and its closing point lie on
/// it (mm).
pub const JOIN: f64 = 1e2 * tol::LINEAR;

/// The angle above which two curves of a section meet at a tangency break
/// (radians).
pub const TANGENT_BREAK: f64 = 1e3 * tol::ANGULAR;

/// One section of a skin; see the module documentation.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    /// The curves, each starting where the one before ends.
    pub segments: Vec<BsplineCurve>,
    /// A closed section's start (a point on it); `None`: where the first
    /// curve starts.
    pub closing_point: Option<DVec3>,
    /// Run the section the other way.
    pub reversed: bool,
}

impl Section {
    pub fn new(segments: Vec<BsplineCurve>) -> Section {
        Section {
            segments,
            closing_point: None,
            reversed: false,
        }
    }

    /// The section of kernel curves over their ranges, converted exactly
    /// (lines, circles and ellipses through their NURBS form, B-spline
    /// curves as they are).
    pub fn from_curves(curves: &[(Curve, f64, f64)]) -> Result<Section, BsplineError> {
        let segments = curves
            .iter()
            .map(|(c, t0, t1)| BsplineCurve::from_curve(c, *t0, *t1).map(|x| x.0))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Section::new(segments))
    }

    pub fn with_closing_point(mut self, p: DVec3) -> Section {
        self.closing_point = Some(p);
        self
    }

    pub fn with_reversed(mut self, reversed: bool) -> Section {
        self.reversed = reversed;
        self
    }
}

/// How the sections are coupled; see the module documentation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Coupling {
    #[default]
    Ratio,
    Tangency,
    Vertex,
    /// Corners and jumps of bend, paired by what tells them apart; one without
    /// a partner in every section is not coupled.
    Curvature,
}

/// The skin's direction at its first or last section.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum EndCondition {
    #[default]
    Free,
    /// The skin leaves the first section (reaches the last) along this
    /// direction.
    Direction(DVec3),
    /// Along this direction too, each point as fast as the sections nearest
    /// the end move it: for sections that are samples of a motion.
    Along(DVec3),
}

/// Options of [`skin`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkinSpec {
    pub coupling: Coupling,
    /// How the sections are spaced in `v`.
    pub parametrization: Parametrization,
    /// The degree across the sections (lowered when there are too few).
    pub degree: usize,
    pub start: EndCondition,
    pub end: EndCondition,
    /// Between the sections the skin does not swing past them (see
    /// `skin/held.rs`): smooth there in its direction only, not in its bend.
    pub held: bool,
}

impl Default for SkinSpec {
    fn default() -> Self {
        SkinSpec {
            coupling: Coupling::Ratio,
            parametrization: Parametrization::ChordLength,
            degree: 3,
            start: EndCondition::Free,
            end: EndCondition::Free,
            held: false,
        }
    }
}

impl SkinSpec {
    pub fn with_coupling(mut self, c: Coupling) -> SkinSpec {
        self.coupling = c;
        self
    }

    pub fn with_ends(mut self, start: EndCondition, end: EndCondition) -> SkinSpec {
        self.start = start;
        self.end = end;
        self
    }
}

/// A skin through sections.
#[derive(Clone, Debug, PartialEq)]
pub struct Skin {
    /// `u` along the sections over `[0, 1]`, `v` across them over `[0, 1]`.
    pub surface: BsplineSurface,
    /// The `v` of every section (`0` first, `1` last).
    pub sections: Vec<f64>,
    /// The sections are closed: the surface is closed in `u` (its edges at
    /// `u = 0` and `u = 1` coincide).
    pub closed: bool,
    /// The `u` of the coupling points (the rows that join corners).
    pub couplings: Vec<f64>,
}

/// Why a skin or a Coons patch was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum SkinError {
    /// Fewer than two sections.
    TooFewSections,
    /// Section `section` has no curve, or a curve of zero length.
    EmptySection { section: usize },
    /// The curves of section `section` do not join end to end.
    NotJoined { section: usize },
    /// Some sections are closed and others open.
    MixedClosure,
    /// The closing point of section `section` is not on it, or the section
    /// is open.
    ClosingPoint { section: usize },
    /// Section `section` has `found` coupling points, the first `expected`.
    CouplingCount {
        section: usize,
        found: usize,
        expected: usize,
    },
    /// The four boundaries of a Coons patch do not meet at their corners.
    Corners,
    /// The underlying B-spline operation failed.
    Bspline(BsplineError),
}

impl std::fmt::Display for SkinError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SkinError::TooFewSections => write!(f, "at least two sections are needed"),
            SkinError::EmptySection { section } => write!(f, "section {section} is empty"),
            SkinError::NotJoined { section } => {
                write!(f, "the curves of section {section} do not join")
            }
            SkinError::MixedClosure => write!(f, "closed and open sections are mixed"),
            SkinError::ClosingPoint { section } => {
                write!(f, "the closing point of section {section} is not on it")
            }
            SkinError::CouplingCount {
                section,
                found,
                expected,
            } => write!(
                f,
                "section {section} has {found} coupling points, {expected} expected"
            ),
            SkinError::Corners => write!(f, "the boundaries do not meet at the corners"),
            SkinError::Bspline(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for SkinError {}

impl From<BsplineError> for SkinError {
    fn from(e: BsplineError) -> Self {
        SkinError::Bspline(e)
    }
}

/// A section's curves oriented and started at its closing point; whether
/// it is closed.
fn prepare(k: usize, s: &Section) -> Result<(Vec<BsplineCurve>, bool), SkinError> {
    if s.segments.is_empty() {
        return Err(SkinError::EmptySection { section: k });
    }
    let mut segs: Vec<BsplineCurve> = s.segments.iter().map(|c| c.to_clamped()).collect();
    if segs.iter().any(|c| c.length() <= tol::LINEAR) {
        return Err(SkinError::EmptySection { section: k });
    }
    for w in segs.windows(2) {
        if w[0].end().distance(w[1].start()) > JOIN {
            return Err(SkinError::NotJoined { section: k });
        }
    }
    let n = segs.len();
    let closed = segs[n - 1].end().distance(segs[0].start()) <= JOIN;
    if s.reversed {
        segs = segs.iter().rev().map(|c| c.reversed()).collect();
    }
    let Some(p) = s.closing_point else {
        return Ok((segs, closed));
    };
    if !closed {
        return Err(SkinError::ClosingPoint { section: k });
    }
    let (mut best, mut at) = (f64::INFINITY, (0, 0.0));
    for (i, c) in segs.iter().enumerate() {
        let (t, q) = c.closest(p);
        if q.distance(p) < best {
            best = q.distance(p);
            at = (i, t);
        }
    }
    if best > JOIN {
        return Err(SkinError::ClosingPoint { section: k });
    }
    let (i, t) = at;
    let c = &segs[i];
    let [a, b] = c.domain();
    let rotated: Vec<BsplineCurve> = if c.eval(a).distance(p) <= JOIN {
        segs[i..].iter().chain(&segs[..i]).cloned().collect()
    } else if c.eval(b).distance(p) <= JOIN {
        segs[i + 1..].iter().chain(&segs[..=i]).cloned().collect()
    } else {
        let (lo, hi) = c.split(t)?;
        let mut v = vec![hi];
        v.extend(segs[i + 1..].iter().cloned());
        v.extend(segs[..i].iter().cloned());
        v.push(lo);
        v
    };
    Ok((rotated, closed))
}

/// The indices `j` (1-based joints between curve `j − 1` and `j`) of the
/// coupling points of a prepared section.
fn coupling_points(segs: &[BsplineCurve], coupling: Coupling) -> Vec<usize> {
    match coupling {
        Coupling::Ratio | Coupling::Curvature => Vec::new(),
        Coupling::Vertex => (1..segs.len()).collect(),
        Coupling::Tangency => (1..segs.len())
            .filter(|&j| {
                let a = segs[j - 1].end_tangent().normalize_or_zero();
                let b = segs[j].start_tangent().normalize_or_zero();
                a.angle_between(b) > TANGENT_BREAK
            })
            .collect(),
    }
}

/// The skin through `sections` in order; see the module documentation.
pub fn skin(sections: &[Section], spec: &SkinSpec) -> Result<Skin, SkinError> {
    crate::diag::refused(
        module_path!(),
        "skin",
        skin_in(sections, spec, &EndFields::default()),
    )
}

/// A direction field at an end section: given a control point of the
/// section and the direction the skin runs from it into the surface, the
/// direction to run along instead (for example that direction laid into a
/// tangent support surface).
pub type EndField<'a> = &'a dyn Fn(DVec3, DVec3) -> DVec3;

/// The end fields of [`skin_with_fields`]; `None`: the spec's condition.
#[derive(Clone, Copy, Default)]
pub struct EndFields<'a> {
    pub start: Option<EndField<'a>>,
    pub end: Option<EndField<'a>>,
}

/// [`skin`] whose end sections are left along a direction field per
/// control column (the tangent supports of a multi-sections surface).
pub fn skin_with_fields(
    sections: &[Section],
    spec: &SkinSpec,
    fields: &EndFields<'_>,
) -> Result<Skin, SkinError> {
    crate::diag::refused(module_path!(), "skin", skin_in(sections, spec, fields))
}

/// The derivative at the first of `points` (the last when `at_end`) of the
/// polynomial through the four nearest that end, `points[k]` at `params[k]`.
fn end_speed(points: &[DVec3], params: &[f64], at_end: bool) -> DVec3 {
    let n = points.len();
    let near: Vec<usize> = if at_end {
        (0..n).rev().take(4).collect()
    } else {
        (0..n).take(4).collect()
    };
    let t = |k: usize| params[near[k]];
    // Lagrange: the derivative of each basis polynomial at node 0.
    (1..near.len())
        .map(|k| {
            let others = (1..near.len()).filter(|&j| j != k);
            let ratio: f64 = others.map(|j| (t(0) - t(j)) / (t(k) - t(j))).product();
            (points[near[k]] - points[near[0]]) * (ratio / (t(k) - t(0)))
        })
        .sum()
}

/// [`skin`] without the log line of a refusal.
fn skin_in(
    sections: &[Section],
    spec: &SkinSpec,
    fields: &EndFields<'_>,
) -> Result<Skin, SkinError> {
    if sections.len() < 2 {
        return Err(SkinError::TooFewSections);
    }
    let prepared = sections
        .iter()
        .enumerate()
        .map(|(k, s)| prepare(k, s))
        .collect::<Result<Vec<_>, _>>()?;
    let closed = prepared[0].1;
    if prepared.iter().any(|p| p.1 != closed) {
        return Err(SkinError::MixedClosure);
    }
    let lengths: Vec<Vec<f64>> = prepared
        .iter()
        .map(|(s, _)| s.iter().map(|c| c.length()).collect())
        .collect();
    // Coupling points and their arc length ratios.
    let joints: Vec<Vec<usize>> = if spec.coupling == Coupling::Curvature {
        let breaks: Vec<Vec<pairing::Break>> = (prepared.iter().zip(&lengths))
            .map(|((s, _), l)| pairing::breaks(s, l))
            .collect();
        pairing::joints(&breaks)
    } else {
        prepared
            .iter()
            .map(|(s, _)| coupling_points(s, spec.coupling))
            .collect()
    };
    let expected = joints[0].len();
    for (k, j) in joints.iter().enumerate() {
        if j.len() != expected {
            return Err(SkinError::CouplingCount {
                section: k,
                found: j.len(),
                expected,
            });
        }
    }
    let cumulative = |l: &[f64]| -> Vec<f64> {
        let total: f64 = l.iter().sum();
        let mut acc = vec![0.0];
        for x in l {
            acc.push(acc[acc.len() - 1] + x / total);
        }
        let n = acc.len();
        acc[n - 1] = 1.0;
        acc
    };
    // The common parameter of every coupling point: the mean ratio.
    let mut common = vec![0.0; expected + 2];
    common[expected + 1] = 1.0;
    for g in 0..expected {
        let mean = joints
            .iter()
            .zip(&lengths)
            .map(|(j, l)| cumulative(l)[j[g]])
            .sum::<f64>()
            / joints.len() as f64;
        common[g + 1] = mean;
    }
    if common
        .windows(2)
        .any(|w| w[1].partial_cmp(&w[0]) != Some(std::cmp::Ordering::Greater))
    {
        return Err(SkinError::Bspline(BsplineError::BadParameter));
    }
    // Every section joined over [0, 1] with its coupling points there.
    let mut curves = Vec::with_capacity(prepared.len());
    for (k, (segs, _)) in prepared.iter().enumerate() {
        let l = &lengths[k];
        let mut bounds = vec![0usize];
        bounds.extend(&joints[k]);
        bounds.push(segs.len());
        let mut breaks = vec![0.0];
        for g in 0..bounds.len() - 1 {
            let (lo, hi) = (bounds[g], bounds[g + 1]);
            let group: f64 = l[lo..hi].iter().sum();
            let (t0, t1) = (common[g], common[g + 1]);
            let mut acc = 0.0;
            for x in &l[lo..hi] {
                acc += x;
                breaks.push(if acc >= group {
                    t1
                } else {
                    t0 + (t1 - t0) * acc / group
                });
            }
        }
        let n = breaks.len();
        breaks[n - 1] = 1.0;
        let c = join_chain(segs, &breaks, JOIN).map_err(|_| SkinError::NotJoined { section: k })?;
        curves.push(c);
    }
    let curves = make_compatible(&curves)?;
    let rational = curves[0].is_rational();
    let nu = curves[0].points().len();
    // Parameters across the sections, from the control columns.
    let columns: Vec<Vec<DVec3>> = (0..nu)
        .map(|i| curves.iter().map(|c| c.points()[i]).collect())
        .collect();
    let vp = averaged_params(&columns, spec.parametrization, false)?;
    let chord = |col: &[DVec3]| -> f64 { col.windows(2).map(|w| w[0].distance(w[1])).sum() };
    let deriv = |cond: EndCondition, w: f64, len: f64, speed: DVec3| match cond {
        EndCondition::Free => None,
        EndCondition::Direction(d) => {
            let d = d.normalize_or_zero() * len * w;
            Some([d.x, d.y, d.z, 0.0])
        }
        EndCondition::Along(d) => {
            let d = d.normalize_or_zero();
            let d = d * speed.dot(d) * w;
            Some([d.x, d.y, d.z, 0.0])
        }
    };
    // A field's direction at the control point `at`, the skin running from
    // it towards `next`; `sign` -1 at the last section (the derivative
    // there points out of the surface).
    let field = |f: Option<EndField<'_>>, at: DVec3, next: DVec3, w: f64, len: f64, sign: f64| {
        f.and_then(|f| {
            let d = f(at, next - at).normalize_or_zero();
            (d != DVec3::ZERO).then(|| {
                let d = d * len * w * sign;
                [d.x, d.y, d.z, 0.0]
            })
        })
    };
    let held = (spec.held && vp.len() > 2).then(|| held::slopes(&columns, &vp));
    let mut cols = Vec::with_capacity(nu);
    let mut layout = None;
    for (i, col) in columns.iter().enumerate() {
        let values: Vec<[f64; 4]> = curves
            .iter()
            .map(|c| {
                let w = c.weight(i);
                let p = c.points()[i] * w;
                [p.x, p.y, p.z, w]
            })
            .collect();
        let len = chord(col);
        let (w0, w1) = (curves[0].weight(i), curves[curves.len() - 1].weight(i));
        let (first, last) = (
            field(fields.start, col[0], col[1], w0, len, 1.0).or(deriv(
                spec.start,
                w0,
                len,
                end_speed(col, &vp, false),
            )),
            field(
                fields.end,
                col[col.len() - 1],
                col[col.len() - 2],
                w1,
                len,
                -1.0,
            )
            .or(deriv(spec.end, w1, len, end_speed(col, &vp, true))),
        );
        let (q, knots, x) = match &held {
            Some(slopes) => {
                let n = values.len();
                let w: Vec<f64> = curves.iter().map(|c| c.weight(i)).collect();
                // Of a point times its weight.
                let along = |k: usize| {
                    let way = |k: usize| (w[k] - w[k - 1]) / (vp[k] - vp[k - 1]);
                    let dw = match k {
                        0 => way(1),
                        k if k == n - 1 => way(k),
                        k => held::mean(way(k), way(k + 1)),
                    };
                    let d = slopes[i][k] * w[k] + col[k] * dw;
                    [d.x, d.y, d.z, dw]
                };
                let mut d: Vec<[f64; 4]> = (0..n).map(along).collect();
                d[0] = first.unwrap_or(d[0]);
                d[n - 1] = last.unwrap_or(d[n - 1]);
                (3, held::knots(&vp), held::controls(&values, &d, &vp))
            }
            None => interpolate_hom(&values, &vp, spec.degree, first, last)?,
        };
        layout = Some((q, knots));
        cols.push(x);
    }
    let (q, kv) = layout.ok_or(SkinError::TooFewSections)?;
    let nv = cols[0].len();
    let mut points = Vec::with_capacity(nu * nv);
    let mut weights = Vec::with_capacity(nu * nv);
    for (i, col) in cols.iter_mut().enumerate() {
        // Weights the sections share stay equal to the last bit, not only up
        // to the solver's rounding: only then does the surface extend past
        // its end sections (`BsplineSurface::extension`), which an offset
        // meeting a slanted end needs.
        let w = curves[0].weight(i);
        if curves.iter().all(|c| (c.weight(i) - w).abs() <= 1e-12 * w) {
            col.iter_mut().for_each(|c| c[3] = w);
        }
        for c in col.iter() {
            if !c[3].is_finite() || c[3] <= 0.0 {
                return Err(SkinError::Bspline(BsplineError::BadWeight {
                    index: points.len(),
                }));
            }
            points.push(DVec3::new(c[0], c[1], c[2]) / c[3]);
            weights.push(c[3]);
        }
    }
    let surface = BsplineSurface::new(
        [curves[0].degree(), q],
        [curves[0].knots().to_vec(), kv],
        [nu, nv],
        points,
        rational.then_some(weights),
    )
    .map_err(|_| SkinError::Bspline(BsplineError::Singular))?;
    Ok(Skin {
        surface,
        sections: vp,
        closed,
        couplings: common[1..=expected].to_vec(),
    })
}

/// A polynomial curve over `[0, 1]` for a Coons boundary: rational curves
/// are approximated within a tenth of the modelling tolerance.
fn polynomial(c: &BsplineCurve) -> Result<BsplineCurve, BsplineError> {
    let c = c.to_clamped();
    let c = if c.is_rational() {
        let [a, b] = c.domain();
        Bspline::approximate(|t| c.eval(t), a, b, false, 3, 0.1 * tol::LINEAR)?.curve
    } else {
        c
    };
    c.reparametrized(0.0, 1.0)
}

/// The bilinear Coons patch of four boundaries: `c0` along `u` at `v = 0`,
/// `c1` along `u` at `v = 1`, `d0` along `v` at `u = 0`, `d1` along `v` at
/// `u = 1` (each run in that direction; corners within [`JOIN`]). The
/// surface is over `[0, 1]²` and has the boundaries as its edges (exactly
/// for polynomial boundaries; rational ones are approximated within a
/// tenth of the modelling tolerance first). Only position (G0) is matched.
pub fn coons(
    c0: &BsplineCurve,
    c1: &BsplineCurve,
    d0: &BsplineCurve,
    d1: &BsplineCurve,
) -> Result<BsplineSurface, SkinError> {
    let [c0, c1, d0, d1] = [c0, c1, d0, d1].map(polynomial);
    let (c0, c1, d0, d1) = (c0?, c1?, d0?, d1?);
    let corners = [
        (c0.start(), d0.start()),
        (c0.end(), d1.start()),
        (c1.start(), d0.end()),
        (c1.end(), d1.end()),
    ];
    if corners.iter().any(|(a, b)| a.distance(*b) > JOIN) {
        return Err(SkinError::Corners);
    }
    let cu = make_compatible(&[c0, c1])?;
    let cv = make_compatible(&[d0, d1])?;
    let su = KnotSpace::of_knots(cu[0].degree(), cu[0].knots(), cu[0].points().len(), false);
    let sv = KnotSpace::of_knots(cv[0].degree(), cv[0].knots(), cv[0].points().len(), false);
    let (p00, p10, p01, p11) = (cu[0].start(), cu[0].end(), cu[1].start(), cu[1].end());
    let at = |u: f64, v: f64| {
        let ru = cu[0].eval(u) * (1.0 - v) + cu[1].eval(u) * v;
        let rv = cv[0].eval(v) * (1.0 - u) + cv[1].eval(v) * u;
        let b = (p00 * (1.0 - u) + p10 * u) * (1.0 - v) + (p01 * (1.0 - u) + p11 * u) * v;
        ru + rv - b
    };
    let us = su.samples(su.degree() + 1);
    let vs = sv.samples(sv.degree() + 1);
    let pu = Projector::new(&su, &us)?;
    let pv = Projector::new(&sv, &vs)?;
    let mut values = Vec::with_capacity(us.len() * vs.len());
    for &u in &us {
        for &v in &vs {
            let p = at(u, v);
            values.push([p.x, p.y, p.z, 1.0]);
        }
    }
    let c = fit_grid(&pu, &pv, us.len(), &values);
    Ok(surface_from(&su, &sv, &c, false)?)
}
