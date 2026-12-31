// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blend (docs/design/gsd-offset-extrapolate-blend.md §3):
//! the surface between two curves, each side point, tangent or curvature
//! continuous with a support sheet the curve lies on.
//!
//! **Coupling.** Both curves are run from 0 to 1, every curve of a chain
//! over the share of the chain's length it has (Ratio coupling). A closed
//! curve starts at its closing point; the second curve runs the way that
//! keeps the blend untwisted (the smaller sum of distances between
//! matching points).
//!
//! **Cross curves.** At every `s` the blend runs from `P1(s)` to `P2(s)`
//! on the quintic Hermite curve with, at each end, the velocity and the
//! acceleration the side's continuity asks for: point continuity the chord
//! `P2 − P1` and no acceleration; tangent continuity `tension · L · D`,
//! `D` the unit direction in the support's tangent plane square to the
//! curve, turned towards the other curve (or away, `flip`), `L` the chord
//! length; curvature continuity adds the acceleration `κ·|V|²·N` of the
//! support's normal curvature `κ` in direction `D`, so the blend and the
//! support share tangent plane and normal curvature across the curve.
//!
//! The surface is fitted within a tenth of the linear tolerance, one patch
//! between every two joints of either curve (corner or tangent).

use super::blend_form::{
    border_lean, from_end, lean_at, leaves, BlendForm, Leaves, Led, MOST_LEAN,
};
use super::{coupling, FIT};
use crate::brep::Solid;
use crate::bspline::{BsplineSurface, FitTarget, KnotSpace};
use crate::check::{check_sheet, Defect};
use crate::gsd_surface::coupled::Along;
use crate::gsd_surface::{grid_sheet, AngleLaw, Chain};
use crate::tol;
use glam::{DVec2, DVec3};
use std::fmt;

/// How a blend meets the support along one of its curves (and how an
/// extrapolation continues its surface).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Continuity {
    /// Through the curve only.
    Point,
    /// Tangent to the support.
    #[default]
    Tangent,
    /// Tangent and with the support's normal curvature.
    Curvature,
}

/// One side of a blend.
#[derive(Clone, Debug)]
pub struct BlendSide<'a> {
    /// The curve (a chain of curves).
    pub curve: &'a Chain,
    /// The sheet the curve lies on (needed for tangent and curvature
    /// continuity).
    pub support: Option<&'a Solid>,
    pub continuity: Continuity,
    /// The length of the tangent, as a share of the distance between the
    /// curves (1: the default).
    pub tension: f64,
    /// The tension at the end of the curve and how it gets there from the one
    /// at the start; on a closed curve it is reached half way round.
    pub tension_end: Option<(f64, AngleLaw)>,
    /// Leave the support away from the other curve.
    pub flip: bool,
    /// Where a closed curve starts (the point of the curve nearest it).
    pub closing: Option<DVec3>,
    /// The rate of the bend, the bulge and led ends.
    pub form: BlendForm,
}

/// The coupling between the two curves.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum BlendSpec {
    /// Points at the same share of each curve's length.
    #[default]
    Ratio,
    /// As [`BlendSpec::Ratio`], with the points of the first curve nearest
    /// each first point joined to those of the second nearest the second.
    /// Closed curves without closing points start at the first pair.
    Points(Vec<[DVec3; 2]>),
}

impl BlendSide<'_> {
    /// The tension at the blend's `s`.
    fn pull(&self, s: f64) -> f64 {
        match self.tension_end {
            None => self.tension,
            // There and back without a crease.
            Some((end, _)) if self.curve.closed => {
                let x = 0.5 - 0.5 * (std::f64::consts::TAU * s).cos();
                self.tension + (end - self.tension) * x
            }
            Some((end, law)) => law.at(self.tension, end, s),
        }
    }
}

/// Why there is no blend.
#[derive(Clone, Debug, PartialEq)]
pub enum BlendError {
    BadValue(&'static str),
    /// Tangent or curvature continuity without a support (side 0 or 1).
    NoSupport {
        side: usize,
    },
    /// The curve does not lie on its support (side, distance).
    OffSupport {
        side: usize,
        distance: f64,
    },
    /// An end of this side shall go on along the border of its support, which
    /// has none there or one that runs too near the curve.
    NoBorder {
        side: usize,
    },
    /// One curve is closed, the other open.
    Mixed,
    /// This pair of coupled points lies beyond another one on one curve and
    /// before it on the other.
    Coupling {
        pair: usize,
    },
    /// The curves touch or the blend degenerates.
    Degenerate,
    /// The surface could not be fitted within the tolerance.
    NotFitted {
        deviation: f64,
    },
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for BlendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BlendError::BadValue(w) => write!(f, "bad value: {w}"),
            BlendError::NoSupport { side } => {
                write!(f, "curve {} needs a support for its continuity", side + 1)
            }
            BlendError::OffSupport { side, distance } => write!(
                f,
                "curve {} lies {distance} away from its support",
                side + 1
            ),
            BlendError::NoBorder { side } => {
                write!(f, "no border of support {} to go on along", side + 1)
            }
            BlendError::Mixed => write!(f, "one curve is closed, the other open"),
            BlendError::Coupling { pair } => {
                write!(f, "coupled points {} cross the others", pair + 1)
            }
            BlendError::Degenerate => write!(f, "the blend degenerates"),
            BlendError::NotFitted { deviation } => {
                write!(f, "the blend is fitted within {deviation} only")
            }
            BlendError::InvalidResult(d) => write!(f, "invalid result: {}", crate::check::said(d)),
        }
    }
}

impl std::error::Error for BlendError {}

/// A chain run over `[0, 1]`, every curve over its share of the length,
/// shifted (closed: start at `shift`) and maybe reversed.
struct Track<'a> {
    chain: &'a Chain,
    /// `breaks[k]..breaks[k + 1]` is curve `k`.
    breaks: Vec<f64>,
    shift: f64,
    reversed: bool,
    /// The track's parameter for the blend's.
    warp: Along,
}

impl<'a> Track<'a> {
    fn new(chain: &'a Chain) -> Option<Track<'a>> {
        let lengths: Vec<f64> = chain.curves.iter().map(|c| c.length()).collect();
        let total: f64 = lengths.iter().sum();
        if !(total > tol::LINEAR) {
            return None;
        }
        let mut breaks = vec![0.0];
        let mut acc = 0.0;
        for l in &lengths {
            acc += l;
            breaks.push(acc / total);
        }
        *breaks.last_mut()? = 1.0;
        Some(Track {
            chain,
            breaks,
            shift: 0.0,
            reversed: false,
            warp: Along::identity(),
        })
    }

    /// The chain's own share for the blend's `s`.
    fn own(&self, s: f64) -> f64 {
        let s = self.warp.at(s);
        let s = if self.reversed { 1.0 - s } else { s };
        if self.chain.closed {
            (s + self.shift).rem_euclid(1.0)
        } else {
            s
        }
    }

    /// The blend's `s` for the chain's own share.
    fn param(&self, own: f64) -> f64 {
        let s = if self.chain.closed {
            (own - self.shift).rem_euclid(1.0)
        } else {
            own
        };
        let s = if self.reversed { 1.0 - s } else { s };
        self.warp.back(s, [0.0, 1.0])
    }

    /// The point and the unit tangent (along the blend's `s`) at `s`.
    fn at(&self, s: f64) -> (DVec3, DVec3) {
        let x = self.own(s).clamp(0.0, 1.0);
        let n = self.chain.curves.len();
        let k = (0..n).find(|&k| x <= self.breaks[k + 1]).unwrap_or(n - 1);
        let c = &self.chain.curves[k];
        let [a, b] = c.domain();
        let span = (self.breaks[k + 1] - self.breaks[k]).max(f64::MIN_POSITIVE);
        let t = a + (b - a) * ((x - self.breaks[k]) / span).clamp(0.0, 1.0);
        let d = c.d1(t).normalize_or_zero();
        (c.eval(t), if self.reversed { -d } else { d })
    }

    /// The blend's `s` of the joints between the chain's curves. Every
    /// joint, not only a corner: each curve runs over its share of the
    /// length at its own speed, so the cross curves' track turns its speed
    /// at a joint even where the chain is tangent (a slot's line meeting
    /// its arc), and a fit across that would never reach the tolerance.
    fn joints(&self) -> Vec<f64> {
        let n = self.chain.curves.len();
        let joints = if self.chain.closed {
            n
        } else {
            n.saturating_sub(1)
        };
        let mut out = Vec::new();
        for j in 0..joints {
            out.push(self.param(self.breaks[j + 1].rem_euclid(1.0)));
        }
        out
    }

    /// The share of the chain nearest `p`.
    fn nearest(&self, p: DVec3) -> f64 {
        let mut best = (f64::INFINITY, 0.0);
        let n = self.chain.curves.len();
        for k in 0..n {
            let c = &self.chain.curves[k];
            let [a, b] = c.domain();
            let t = c.closest(p).0.clamp(a, b);
            let d = c.eval(t).distance(p);
            if d < best.0 {
                let x = self.breaks[k] + (self.breaks[k + 1] - self.breaks[k]) * (t - a) / (b - a);
                best = (d, x);
            }
        }
        best.1
    }
}

/// The support's normal at `p` (the nearest face), the distance to it, the
/// face and its parameters there.
pub(crate) fn support_normal(support: &Solid, p: DVec3) -> Option<(DVec3, f64, usize, DVec2)> {
    let mut best: Option<(DVec3, f64, usize, DVec2)> = None;
    for (f, face) in support.faces.iter().enumerate() {
        let uv = face.surface.project(p);
        let d = face.surface.eval(uv).distance(p);
        if best.is_none_or(|b| d < b.1) {
            best = Some((face.normal(uv), d, f, uv));
        }
    }
    best
}

/// The surface between the two sides (see the module documentation).
/// Passes [`check_sheet`].
pub fn blend(sides: [&BlendSide; 2], coupling: BlendSpec) -> Result<Solid, BlendError> {
    crate::diag::refused(module_path!(), "blend", blend_in(sides, coupling))
}

/// What one side gives a cross curve at `s`.
struct End {
    p: DVec3,
    /// How the side leaves its support (None: point).
    frame: Option<Leaves>,
}

/// Steps back into a support for the change of its bend, a share of the distance
/// of both curves.
const RATE_STEP: f64 = 2e-3;

/// The point at `t` of the Bezier curve with the control points `q`.
fn bernstein(q: &[DVec3], t: f64) -> DVec3 {
    let mut q = q.to_vec();
    for left in (1..q.len()).rev() {
        for k in 0..left {
            q[k] = q[k].lerp(q[k + 1], t);
        }
    }
    q[0]
}

fn blend_in(sides: [&BlendSide; 2], coupling: BlendSpec) -> Result<Solid, BlendError> {
    for (i, side) in sides.iter().enumerate() {
        let end = side.tension_end.map_or(side.tension, |e| e.0);
        if ![side.tension, end]
            .iter()
            .all(|t| t.is_finite() && *t > 0.0)
        {
            return Err(BlendError::BadValue("the tension must be positive"));
        }
        if !(side.form.bulge.abs() <= 20.0) {
            return Err(BlendError::BadValue("the bulge must be a number up to 20"));
        }
        if side.continuity != Continuity::Point && side.support.is_none() {
            return Err(BlendError::NoSupport { side: i });
        }
    }
    let closed = sides[0].curve.closed;
    if closed != sides[1].curve.closed {
        return Err(BlendError::Mixed);
    }
    let mut tracks = [
        Track::new(sides[0].curve).ok_or(BlendError::Degenerate)?,
        Track::new(sides[1].curve).ok_or(BlendError::Degenerate)?,
    ];
    for (track, side) in tracks.iter_mut().zip(sides) {
        if closed {
            if let Some(c) = side.closing {
                track.shift = track.nearest(c);
            }
        }
    }
    let pairs: &[[DVec3; 2]] = match &coupling {
        BlendSpec::Ratio => &[],
        BlendSpec::Points(pairs) => pairs,
    };
    if let ([p, ..], true, [None, None]) = (pairs, closed, sides.map(|s| s.closing)) {
        for (track, p) in tracks.iter_mut().zip(p) {
            track.shift = track.nearest(*p);
        }
    }
    // The second curve runs the way of less twist.
    let spread = |tracks: &[Track; 2]| -> f64 {
        (0..=32)
            .map(|i| {
                let s = i as f64 / 32.0;
                tracks[0].at(s).0.distance(tracks[1].at(s).0)
            })
            .sum()
    };
    let straight = spread(&tracks);
    tracks[1].reversed = true;
    if spread(&tracks) >= straight {
        tracks[1].reversed = false;
    }
    let warp = |tracks: &[Track; 2]| {
        let at = |p: &[DVec3; 2]| [0, 1].map(|i| tracks[i].param(tracks[i].nearest(p[i])));
        coupling::warp(&pairs.iter().map(at).collect::<Vec<_>>(), closed)
    };
    // The pairs may tell the way better than the twist does.
    let mut run = warp(&tracks);
    if run.is_err() {
        tracks[1].reversed = !tracks[1].reversed;
        run = warp(&tracks).or(run);
    }
    tracks[1].warp = run.map_err(|pair| BlendError::Coupling { pair })?;
    // The supports along each curve, and the side of the curve to leave by.
    let mut signs = [1.0, 1.0];
    for i in 0..2 {
        let Some(support) = sides[i].support else {
            continue;
        };
        if sides[i].continuity == Continuity::Point {
            continue;
        }
        let mut toward = 0.0;
        for k in 0..=16 {
            let s = k as f64 / 16.0;
            let (p, t) = tracks[i].at(s);
            let (n, d, _, _) = support_normal(support, p).ok_or(BlendError::Degenerate)?;
            // A curve made on the support (an intersection, a split's
            // edge, a projection) lies on it within its fit only: within
            // the merging distance it is on it, as Join sews the blend to
            // the support within that distance.
            if d > crate::sew::MERGE_DISTANCE {
                return Err(BlendError::OffSupport {
                    side: i,
                    distance: d,
                });
            }
            let q = tracks[1 - i].at(s).0;
            toward += n.cross(t).dot(q - p);
        }
        signs[i] = if toward >= 0.0 { 1.0 } else { -1.0 };
        if sides[i].flip {
            signs[i] = -signs[i];
        }
    }
    // The turn of each side's direction at its ends, along its border.
    let mut leans = [[0.0; 2]; 2];
    for i in 0..2 {
        let (Some(support), false) = (sides[i].support, closed) else {
            continue;
        };
        if sides[i].continuity == Continuity::Point {
            continue;
        }
        for (e, lean) in leans[i].iter_mut().enumerate() {
            if sides[i].form.ends[e] == Led::Square {
                continue;
            }
            let (p, t) = tracks[i].at(e as f64);
            let (n, ..) = support_normal(support, p).ok_or(BlendError::Degenerate)?;
            let d = (n.cross(t) * signs[i]).normalize_or_zero();
            let found = border_lean(support, p, t, d).filter(|x| x.abs() <= MOST_LEAN);
            *lean = found.ok_or(BlendError::NoBorder { side: i })?;
        }
    }
    let end = |i: usize, s: f64| -> End {
        let (p, t) = tracks[i].at(s);
        let frame = match (sides[i].support, sides[i].continuity) {
            (Some(support), c) if c != Continuity::Point => {
                support_normal(support, p).map(|(n, _, f, uv)| {
                    let square = (n.cross(t) * signs[i]).normalize_or_zero();
                    let along = (t - n * t.dot(n)).normalize_or_zero();
                    let (sin, cos) = lean_at(leans[i], s).sin_cos();
                    let d = square * cos + along * sin;
                    let curved = c == Continuity::Curvature;
                    let far = tracks[1 - i].at(s).0.distance(p);
                    let rate = (curved && sides[i].form.rate).then_some(RATE_STEP * far);
                    leaves(support, f, uv, [p, d, n], curved, rate)
                })
            }
            _ => None,
        };
        End { p, frame }
    };
    let rated = (sides.iter()).any(|s| s.form.rate && s.continuity == Continuity::Curvature);
    let across = if rated { 7 } else { 5 };
    let point = |uv: DVec2| -> DVec3 {
        let (s, v) = (uv.x, uv.y);
        let (a, b) = (end(0, s), end(1, s));
        let chord = b.p - a.p;
        let l = chord.length();
        let ders = |i: usize, end: &End, chord: DVec3| match &end.frame {
            Some(leave) => leave.derivatives(sides[i].pull(s) * l, sides[i].form.bulge, l),
            None => [chord, DVec3::ZERO, DVec3::ZERO],
        };
        // Both leave their own curve; side 2 is arrived at the other way.
        let (one, two) = (ders(0, &a, chord), ders(1, &b, -chord));
        let t = v;
        if rated {
            let (p, q) = (from_end(a.p, one), from_end(b.p, two));
            let all = [p[0], p[1], p[2], p[3], q[3], q[2], q[1], q[0]];
            return bernstein(&all, t);
        }
        let (va, aa, vb, ab) = (one[0], one[1], -two[0], two[1]);
        let (t2, t3) = (t * t, t * t * t);
        let (t4, t5) = (t3 * t, t3 * t2);
        let h0 = 1.0 - 10.0 * t3 + 15.0 * t4 - 6.0 * t5;
        let h1 = t - 6.0 * t3 + 8.0 * t4 - 3.0 * t5;
        let h2 = 0.5 * t2 - 1.5 * t3 + 1.5 * t4 - 0.5 * t5;
        let h3 = 0.5 * t3 - t4 + 0.5 * t5;
        let h4 = -4.0 * t3 + 7.0 * t4 - 3.0 * t5;
        let h5 = 10.0 * t3 - 15.0 * t4 + 6.0 * t5;
        a.p * h0 + va * h1 + aa * h2 + ab * h3 + vb * h4 + b.p * h5
    };
    // The curves must not touch.
    for k in 0..=32 {
        let s = k as f64 / 32.0;
        if tracks[0].at(s).0.distance(tracks[1].at(s).0) <= tol::LINEAR {
            return Err(BlendError::Degenerate);
        }
    }
    // One patch between every two corners.
    let mut cuts: Vec<f64> = vec![0.0, 1.0];
    cuts.extend(tracks[0].joints());
    cuts.extend(tracks[1].joints());
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|x, y| (*x - *y).abs() <= 1e-6);
    let cuts: Vec<f64> = cuts
        .iter()
        .copied()
        .filter(|&c| (0.0..=1.0).contains(&c))
        .collect();
    let target = FitTarget {
        point: &point,
        weight: None,
    };
    let mut row = Vec::new();
    for w in cuts.windows(2) {
        if w[1] - w[0] <= 1e-6 {
            continue;
        }
        let su = KnotSpace::uniform(3, w[0], w[1], 4, false).map_err(|_| BlendError::Degenerate)?;
        let sv =
            KnotSpace::uniform(across, 0.0, 1.0, 1, false).map_err(|_| BlendError::Degenerate)?;
        let fit = BsplineSurface::approximate(&target, su, sv, FIT).map_err(|e| match e {
            crate::bspline::BsplineError::NotWithinTolerance { deviation } => {
                BlendError::NotFitted { deviation }
            }
            _ => BlendError::Degenerate,
        })?;
        // The fit meets the curves only at its points: its two sides are
        // moved onto them, so the blend's edges are the curves and a Join
        // with the elements they bound is exact.
        let mut surface = fit.surface;
        for (k, side) in sides.iter().enumerate() {
            let on_curve = |p: DVec3| {
                side.curve
                    .curves
                    .iter()
                    .map(|c| c.closest(p).1)
                    .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
                    .unwrap_or(p)
            };
            let side = crate::bspline::PatchSide {
                dir: 1,
                end: k == 1,
            };
            if let Some(snapped) = surface.snap_side(side, &on_curve) {
                surface = snapped.surface;
            }
        }
        row.push(surface);
    }
    if row.is_empty() {
        return Err(BlendError::Degenerate);
    }
    let sheet = grid_sheet(&[row], closed, false).map_err(|_| BlendError::Degenerate)?;
    check_sheet(&sheet).map_err(BlendError::InvalidResult)?;
    Ok(sheet)
}
