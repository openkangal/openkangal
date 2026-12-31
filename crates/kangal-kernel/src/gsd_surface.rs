// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sweep, Multi-Sections Surface and Fill of Surface Design
//! (docs/design/surfaces.md): open sheets built on the skin and Coons patch of
//! [`crate::bspline`].
//!
//! - **Chains.** Every input is a chain of curves ([`chain`]): the pieces
//!   are put end to end in whatever order and direction they come, and the
//!   chain is closed when its two ends meet.
//! - **Sweeps.** An explicit sweep moves a profile along a guide by the
//!   guide's rotation-minimizing frame (the double reflection method) and
//!   skins through the profile placed at stations of each guide curve; a
//!   circle sweep about a centre curve does the same with a circle in the
//!   plane normal to the curve. A closed guide spreads the twist the frame
//!   gathers over one turn along it, so the sheet closes. The guide must be
//!   tangent continuous ([`SurfError::GuideCorner`]). A line sweep is the
//!   ruled surface between two guides; a circle sweep through three guides
//!   skins the arcs through their points at the same length ratio.
//! - **Multi-sections.** The skin through the sections in order, with the
//!   coupling of [`crate::bspline::Coupling`]: open sections are run in the
//!   direction whose start is nearer the previous section's start, closed
//!   ones start at their closing point and turn the way the previous one
//!   does.
//! - **Fill.** A closed boundary in one plane becomes a planar face; any
//!   other is cut into four sides (at its four sharpest corners, the longest
//!   side halved while there are fewer) and filled by the Coons patch of
//!   the sides. Only position (G0) is matched.
//!
//! The sheet of one or more patches ([`grid_sheet`]) shares the edges
//! between neighbouring patches; a skin closed around its sections is cut
//! at its coupling rows (in two at least) so no face meets itself.

use crate::brep::{CoEdge, Solid};
use crate::bspline::{
    coons, join_chain, skin, BsplineCurve, BsplineError, BsplineSurface, Coupling, Interpolation,
    Section, Skin, SkinError, SkinSpec, SECTION_JOIN, TANGENT_BREAK,
};
use crate::curve::Curve;
use crate::geom::Plane;
use crate::surface::Surface;
use crate::tol;
use crate::transform::Transform;
use crate::wireframe::Piece;
use glam::{DMat3, DVec2, DVec3};
use std::sync::Arc;

mod cardinal;
mod carried;
mod conic;
pub(crate) mod coupled;
mod fill_corner;
mod fill_disc;
mod fill_energy;
mod fill_polygon;
mod fill_rim;
mod fill_sides;
mod fitted;
mod guide_sides;
mod guided_profile;
mod hung;
mod joint;
mod light_patch;
mod lighter_sheet;
mod multi_ends;
mod multi_spine;
mod netted;
mod network;
mod network_border;
#[path = "gsd_surface_options.rs"]
mod options;
mod paced;
mod paths;
pub mod plate;
#[cfg(test)]
mod shape_tests;
mod stations;
mod subtypes;
mod tangent_points;
#[cfg(test)]
mod tests_depth;
#[cfg(test)]
mod tests_ends;
#[cfg(test)]
mod tests_fill;
#[cfg(test)]
mod tests_guides;
#[cfg(test)]
mod tests_netted;
mod through_rows;
mod track;
mod value;
pub use carried::{extrude_curves, revolve_curves, CarryError};
pub use conic::conic_curve;
pub(crate) use fill_corner::{fill_corner, CornerFill};
pub use fill_energy::{fill_energy, Outline};
pub(crate) use fill_rim::step as smooth_step;
pub use fill_sides::{
    fill_pulled, fill_sides, fill_through, FaceEdge, FillSide, Filled, SideReading, SupportFace,
};
pub(crate) use fitted::nodes;
pub use guided_profile::{sweep_explicit_carried, sweep_folds, Carry, Fold, HeldBy};
pub use hung::{hung, Hang};
pub use joint::{joint, Joint, JointError, JointRim};
pub use light_patch::{light_patch, side_between, LightError, LightPatch};
pub use lighter_sheet::{lighter_sheet, Lightened};
pub use netted::{netted, Netting};
pub use network::{network, network_on, network_within, NETWORK_GAP};
pub(crate) use options::node_grid;
pub use options::{
    fill_with, multi_sections_curved, multi_sections_with, sweep_draft, sweep_explicit_with,
    sweep_line_with, AngleLaw, ExplicitOptions, FillOptions, MultiOptions, TENSIONS,
};
pub use paced::{corner_count, matched, paired, sides_of, Paced, Pair};
pub use paths::{relimited, smoothed, smoothed_to, started_at, PathLimit, PathLimits};
pub use subtypes::{
    shares, sweep_circle_shape, sweep_conic, sweep_explicit_law, sweep_line_shape, sweep_pipe_law,
    CircleShape, ConicSpec, LineShape, Tangency,
};
pub use through_rows::{through_rows, RowsError, RowsSheet};
pub use value::{LawFn, Value};

/// Sections of a circle sweep through three guides.
const ARC_SECTIONS: usize = 24;

/// Samples of a curve that has no exact NURBS form (a sketch spline, an
/// intersection curve): the cubic through them, with its end tangents.
const SAMPLES: usize = 48;

/// Why a surface was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum SurfError {
    /// An input has no curve.
    Empty,
    /// The curves of an input do not make one chain.
    NotChained,
    /// The guide (or centre curve) is not tangent continuous.
    GuideCorner,
    /// The Fill boundary is not closed.
    Open,
    /// Three guides meet a line at some station: no circle through them.
    Collinear,
    /// The radius is zero or not finite.
    Radius,
    /// The size of a swept profile is zero, negative or not finite.
    Scale,
    /// A profile that is to move by itself does not lie in a plane.
    NotFlat,
    /// The two points of a profile for its two guides are one.
    Anchors,
    /// A net of curves needs two curves each way (one to close a ring).
    NetworkFew,
    /// Two curves of a net (0-based in either list) do not meet.
    NetworkMiss {
        u: usize,
        v: usize,
        gap: f64,
    },
    /// The curves of a net do not cross in one order, or only some are
    /// closed.
    NetworkOrder,
    /// A curve of a net (0-based in the order across) that ends on a support
    /// of the border does not leave it in its tangent plane.
    NetworkTangent {
        curve: usize,
        angle: f64,
    },
    /// The supports of two borders that meet cannot both be followed.
    NetworkCorner {
        angle: f64,
    },
    /// Along a closed guide the size or the turn does not end as it starts.
    NotRound,
    /// Two curves opposite each other: one closed, one open.
    OpenAndClosed,
    /// Two curves opposite each other have different numbers of corners.
    CornersApart,
    /// A patch or a frame degenerates.
    Degenerate,
    /// A multi-sections guide does not cross a section (both 0-based).
    GuideMiss {
        guide: usize,
        section: usize,
    },
    /// A line sweep with both lengths zero.
    Length,
    /// The draft direction is along the guide somewhere.
    DraftAlong,
    /// The spine does not cross the plane of a section (0-based).
    SpineMiss {
        section: usize,
    },
    /// The sections do not follow each other along the spine, or it is
    /// closed.
    SpineOrder,
    /// A tension on a fill of one patch, which has none.
    FillTension,
    /// A limit does not cross the path of a sweep, both leave nothing of it,
    /// or a closed path has only one.
    PathLimit,
    /// The deviation a path may be smoothed within is not above zero.
    Deviation,
    /// A tension at an end of a multi-sections surface is out of
    /// [`TENSIONS`].
    Tension,
    /// A section (both 0-based) does not cross the guide in the tangent plane
    /// of the surface the guide lies on.
    GuideTangent {
        guide: usize,
        section: usize,
        angle: f64,
    },
    /// A section (both 0-based) does not bend as the surface the guide lies
    /// on where it crosses it.
    GuideBend {
        guide: usize,
        section: usize,
    },
    /// An end is to run on without a spine or a guide to say how far.
    NoLimit,
    /// A coupling (0-based) without one point on every section.
    CouplingPoints {
        coupling: usize,
    },
    /// A coupling point is not on its section (both 0-based).
    CouplingOff {
        coupling: usize,
        section: usize,
    },
    /// The couplings cross each other, or a corner, between the sections.
    CouplingOrder {
        section: usize,
    },
    /// No line, circle or conic fits the guides at this share of the spine.
    NoShape {
        at: f64,
    },
    /// A conic sweep needs guides and tangencies that add up to five, or two
    /// of each and a parameter between 0 and 1.
    ConicSpec,
    /// The guides share no part of the spine.
    GuidesApart,
    /// Curvature continuity on a smooth-sided boundary of fewer than three
    /// corners that is not smooth all round.
    FillCorners,
    /// A support of a fill of least bend stands too steep over the plane of the
    /// boundary.
    FillSteep,
    /// A point a fill of least bend is to pass lies beside it.
    FillOutside,
    /// No smooth sheet between the two curves unrolls.
    NoRulings,
    /// The number of flat pieces is out of range.
    Pieces,
    /// The surface is only followed within this distance.
    NotFitted {
        deviation: f64,
    },
    Skin(SkinError),
}

impl std::fmt::Display for SurfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SurfError::Empty => write!(f, "an input has no curve"),
            SurfError::NotChained => write!(f, "the curves do not make one chain"),
            SurfError::GuideCorner => write!(f, "the guide is not tangent continuous"),
            SurfError::Open => write!(f, "the boundary is not closed"),
            SurfError::Collinear => write!(f, "the three guides meet a line"),
            SurfError::Scale => write!(f, "the size of the profile must be positive"),
            SurfError::NotFlat => write!(f, "the profile does not lie in a plane"),
            SurfError::Anchors => write!(f, "the two points of the profile are one"),
            SurfError::NetworkFew => write!(f, "a net needs two curves each way"),
            SurfError::NetworkMiss { u, v, gap } => write!(
                f,
                "curve {} of one way and {} of the other pass at {gap:.3}",
                u + 1,
                v + 1
            ),
            SurfError::NetworkOrder => write!(f, "the curves of the net cross in no one order"),
            SurfError::NetworkTangent { curve, angle } => write!(
                f,
                "curve {} of the net leaves the support at {:.3} deg",
                curve + 1,
                angle.to_degrees()
            ),
            SurfError::NetworkCorner { angle } => write!(
                f,
                "the supports leave {:.3} deg at a corner of the net",
                angle.to_degrees()
            ),
            SurfError::NotRound => write!(f, "the size or turn does not close along the guide"),
            SurfError::OpenAndClosed => write!(f, "one curve is closed, the other open"),
            SurfError::CornersApart => write!(f, "the curves have different numbers of corners"),
            SurfError::Radius => write!(f, "the radius must be positive"),
            SurfError::Degenerate => write!(f, "the surface degenerates"),
            SurfError::GuideMiss { guide, section } => write!(
                f,
                "guide {} does not cross section {}",
                guide + 1,
                section + 1
            ),
            SurfError::Length => write!(f, "both lengths are zero"),
            SurfError::DraftAlong => write!(f, "the draft direction runs along the guide"),
            SurfError::SpineMiss { section } => write!(
                f,
                "the spine does not cross the plane of section {}",
                section + 1
            ),
            SurfError::SpineOrder => {
                write!(f, "the sections do not follow each other along the spine")
            }
            SurfError::FillTension => write!(f, "a fill of one patch has no tension"),
            SurfError::PathLimit => write!(f, "the limits leave no part of the path"),
            SurfError::Deviation => write!(f, "the deviation must be positive"),
            SurfError::Tension => write!(
                f,
                "the tension must be between {} and {}",
                TENSIONS[0], TENSIONS[1]
            ),
            SurfError::GuideTangent {
                guide,
                section,
                angle,
            } => write!(
                f,
                "section {} leaves the support of guide {} at {:.2} deg",
                section + 1,
                guide + 1,
                angle.to_degrees()
            ),
            SurfError::GuideBend { guide, section } => write!(
                f,
                "section {} does not bend as the support of guide {}",
                section + 1,
                guide + 1
            ),
            SurfError::NoLimit => write!(f, "an open end needs a spine or a guide"),
            SurfError::CouplingPoints { coupling } => write!(
                f,
                "coupling {} needs one point on every section",
                coupling + 1
            ),
            SurfError::CouplingOff { coupling, section } => write!(
                f,
                "coupling {} has no point on section {}",
                coupling + 1,
                section + 1
            ),
            SurfError::CouplingOrder { section } => {
                write!(f, "the couplings cross at section {}", section + 1)
            }
            SurfError::NoShape { at } => write!(
                f,
                "no profile fits the guides at {:.0} % of the spine",
                100.0 * at
            ),
            SurfError::ConicSpec => write!(
                f,
                "a conic needs two guides with both tangencies and a parameter between 0 and 1, \
                 three with both, four with the first, or five"
            ),
            SurfError::GuidesApart => write!(f, "the guides share no part of the spine"),
            SurfError::FillCorners => write!(
                f,
                "curvature continuity needs a smooth boundary or one with three corners or more"
            ),
            SurfError::FillSteep => write!(
                f,
                "a support stands too steep over the plane of the boundary"
            ),
            SurfError::FillOutside => write!(f, "a passing point lies beside the boundary"),
            SurfError::NoRulings => write!(f, "no smooth sheet between the curves lies flat"),
            SurfError::Pieces => write!(f, "the number of flat pieces cannot be used"),
            SurfError::NotFitted { deviation } => {
                write!(f, "the surface is followed within {deviation:.1e} mm only")
            }
            SurfError::Skin(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for SurfError {}

impl From<SkinError> for SurfError {
    fn from(e: SkinError) -> Self {
        SurfError::Skin(e)
    }
}

impl From<BsplineError> for SurfError {
    fn from(e: BsplineError) -> Self {
        SurfError::Skin(SkinError::Bspline(e))
    }
}

/// Curves end to end, each starting where the one before ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub curves: Vec<BsplineCurve>,
    /// The last curve ends where the first starts.
    pub closed: bool,
}

impl Chain {
    pub fn start(&self) -> DVec3 {
        self.curves[0].start()
    }

    pub fn end(&self) -> DVec3 {
        self.curves[self.curves.len() - 1].end()
    }

    /// The chain run the other way.
    pub fn reversed(&self) -> Chain {
        Chain {
            curves: self.curves.iter().rev().map(|c| c.reversed()).collect(),
            closed: self.closed,
        }
    }

    /// Points along every curve (the last one's end included).
    fn samples(&self, per: usize) -> Vec<DVec3> {
        let mut out = Vec::new();
        for c in &self.curves {
            let [a, b] = c.domain();
            for i in 0..per {
                out.push(c.eval(a + (b - a) * i as f64 / per as f64));
            }
        }
        out.push(self.end());
        out
    }

    /// The area vector of the polygon of its samples (Newell): normal to a
    /// planar closed chain, the chain turning counter-clockwise about it.
    pub(crate) fn area(&self) -> DVec3 {
        let p = self.samples(16);
        let c = p.iter().copied().sum::<DVec3>() / p.len() as f64;
        let mut a = DVec3::ZERO;
        for w in p.windows(2) {
            a += (w[0] - c).cross(w[1] - c);
        }
        0.5 * a
    }

    /// Every joint is smooth (the closing one too on a closed chain).
    fn smooth(&self) -> bool {
        let n = self.curves.len();
        let joints = if self.closed { n } else { n - 1 };
        (0..joints).all(|j| {
            let a = self.curves[j].end_tangent().normalize_or_zero();
            let b = self.curves[(j + 1) % n].start_tangent().normalize_or_zero();
            a.angle_between(b) <= TANGENT_BREAK
        })
    }
}

/// The B-spline form of a piece, run from its first parameter to its
/// second (backwards when the second is smaller).
pub fn to_bspline((curve, [t0, t1]): &Piece) -> Result<BsplineCurve, SurfError> {
    let (a, b) = (t0.min(*t1), t0.max(*t1));
    let made = match BsplineCurve::from_curve(curve, a, b) {
        Ok((c, _)) => c,
        Err(BsplineError::Unsupported(_)) => {
            let points: Vec<DVec3> = (0..=SAMPLES)
                .map(|i| curve.eval(a + (b - a) * i as f64 / SAMPLES as f64))
                .collect();
            let opts = Interpolation {
                start_tangent: Some(curve.d1(a)),
                end_tangent: Some(curve.d1(b)),
                ..Default::default()
            };
            BsplineCurve::interpolate(&points, &opts)?
        }
        Err(e) => return Err(e.into()),
    };
    Ok(if t1 < t0 { made.reversed() } else { made })
}

/// The pieces as one chain: in an order and a direction where each starts
/// where the one before ends (the first keeps its direction).
pub fn chain(pieces: &[Piece]) -> Result<Chain, SurfError> {
    if pieces.is_empty() {
        return Err(SurfError::Empty);
    }
    let ends: Vec<[DVec3; 2]> = pieces
        .iter()
        .map(|(c, [a, b])| [c.eval(*a), c.eval(*b)])
        .collect();
    let n = pieces.len();
    let mut used = vec![false; n];
    used[0] = true;
    let mut order = std::collections::VecDeque::from([(0usize, false)]);
    let (mut head, mut tail) = (ends[0][0], ends[0][1]);
    // The unused piece with an end nearest `at`, and whether it is its
    // `far` end (the piece then runs backwards to continue the chain).
    let nearest = |used: &[bool], at: DVec3, far: usize| -> Option<(usize, bool)> {
        let mut best: Option<(usize, bool, f64)> = None;
        for i in (0..n).filter(|&i| !used[i]) {
            for (side, rev) in [(1 - far, false), (far, true)] {
                let d = ends[i][side].distance(at);
                if d <= SECTION_JOIN && best.is_none_or(|b| d < b.2) {
                    best = Some((i, rev, d));
                }
            }
        }
        best.map(|b| (b.0, b.1))
    };
    loop {
        // After the tail: a piece starting there (or ending, reversed).
        if let Some((i, rev)) = nearest(&used, tail, 1) {
            used[i] = true;
            order.push_back((i, rev));
            tail = ends[i][if rev { 0 } else { 1 }];
            continue;
        }
        // Before the head: a piece ending there (or starting, reversed).
        if let Some((i, rev)) = nearest(&used, head, 0) {
            used[i] = true;
            order.push_front((i, rev));
            head = ends[i][if rev { 1 } else { 0 }];
            continue;
        }
        break;
    }
    if used.iter().any(|u| !u) {
        return Err(SurfError::NotChained);
    }
    let curves = order
        .iter()
        .map(|&(i, rev)| to_bspline(&pieces[i]).map(|c| if rev { c.reversed() } else { c }))
        .collect::<Result<Vec<_>, _>>()?;
    if curves.iter().any(|c| c.length() <= tol::LINEAR) {
        return Err(SurfError::Empty);
    }
    let closed = head.distance(tail) <= SECTION_JOIN;
    Ok(Chain { curves, closed })
}

/// A sheet of patches in a grid: `patches[k][i]` is row `k` (along `v`),
/// column `i` (along `u`); the `v = end` row of one patch is the `v =
/// start` row of the patch above it, the `u = end` column of one the `u =
/// start` column of the next. `closed_u` (`closed_v`) joins the last
/// column (row) to the first. Edges between patches are shared.
pub fn grid_sheet(
    patches: &[Vec<BsplineSurface>],
    closed_u: bool,
    closed_v: bool,
) -> Result<Solid, SurfError> {
    if patches.is_empty() || patches[0].is_empty() {
        return Err(SurfError::Empty);
    }
    // A closed direction needs two patches at least (no face meets itself).
    let mut grid: Vec<Vec<BsplineSurface>> = patches.to_vec();
    if closed_u && grid[0].len() == 1 {
        grid = grid
            .iter()
            .map(|row| halves(&row[0], 0))
            .collect::<Result<_, _>>()?;
    }
    if closed_v && grid.len() == 1 {
        let split: Vec<[BsplineSurface; 2]> = grid[0]
            .iter()
            .map(|p| halves(p, 1).map(|h| [h[0].clone(), h[1].clone()]))
            .collect::<Result<_, _>>()?;
        grid = vec![
            split.iter().map(|h| h[0].clone()).collect(),
            split.iter().map(|h| h[1].clone()).collect(),
        ];
    }
    let m = grid.len();
    let n = grid[0].len();
    if grid.iter().any(|row| row.len() != n) {
        return Err(SurfError::Degenerate);
    }
    let cols = if closed_u { n } else { n + 1 };
    let rows = if closed_v { m } else { m + 1 };
    let corner = |i: usize, k: usize| -> DVec3 {
        let p = &grid[k.min(m - 1)][i.min(n - 1)];
        let d = p.domain();
        let u = if i < n { d[0][0] } else { d[0][1] };
        let v = if k < m { d[1][0] } else { d[1][1] };
        p.eval(DVec2::new(u, v))
    };
    let mut s = Solid::default();
    let vid: Vec<Vec<usize>> = (0..rows)
        .map(|k| (0..cols).map(|i| s.add_vertex(corner(i, k))).collect())
        .collect();
    let vat = |i: usize, k: usize| vid[k % rows][i % cols];
    let mut u_edges = vec![vec![0; n]; rows];
    for (k, row) in u_edges.iter_mut().enumerate() {
        for (i, e) in row.iter_mut().enumerate() {
            let (p, at_end) = if k < m {
                (&grid[k][i], false)
            } else {
                (&grid[m - 1][i], true)
            };
            let d = p.domain()[1];
            let c = p.iso(1, if at_end { d[1] } else { d[0] })?;
            let dom = c.domain();
            *e = s.add_edge(
                Curve::Bspline(Arc::new(c)),
                dom,
                vat(i, k),
                vat(i + 1, k),
                false,
            );
        }
    }
    let mut v_edges = vec![vec![0; cols]; m];
    for (k, row) in v_edges.iter_mut().enumerate() {
        for (i, e) in row.iter_mut().enumerate() {
            let (p, at_end) = if i < n {
                (&grid[k][i], false)
            } else {
                (&grid[k][n - 1], true)
            };
            let d = p.domain()[0];
            let c = p.iso(0, if at_end { d[1] } else { d[0] })?;
            let dom = c.domain();
            *e = s.add_edge(
                Curve::Bspline(Arc::new(c)),
                dom,
                vat(i, k),
                vat(i, k + 1),
                false,
            );
        }
    }
    let mut faces = Vec::with_capacity(m * n);
    for (k, row) in grid.iter().enumerate() {
        for (i, p) in row.iter().enumerate() {
            faces.push(s.add_face(
                Surface::Bspline(Arc::new(p.clone())),
                false,
                vec![vec![
                    CoEdge::fwd(u_edges[k][i]),
                    CoEdge::fwd(v_edges[k][(i + 1) % cols]),
                    CoEdge::rev(u_edges[(k + 1) % rows][i]),
                    CoEdge::rev(v_edges[k][i]),
                ]],
            ));
        }
    }
    s.add_lump(faces);
    Ok(s.into_sheet())
}

/// `p` cut in two halves across direction `dir`.
fn halves(p: &BsplineSurface, dir: usize) -> Result<Vec<BsplineSurface>, SurfError> {
    let d = p.domain();
    let [a, b] = d[dir];
    let mid = 0.5 * (a + b);
    let cut = |lo: f64, hi: f64| {
        let (u, v) = if dir == 0 {
            ([lo, hi], d[1])
        } else {
            (d[0], [lo, hi])
        };
        p.sub_patch(u, v).map_err(|_| SurfError::Degenerate)
    };
    Ok(vec![cut(a, mid)?, cut(mid, b)?])
}

/// The columns of a skin: one when it is open, cut at its coupling rows
/// (two at least) when it is closed around its sections.
fn columns(skin: &Skin) -> Result<Vec<BsplineSurface>, SurfError> {
    let d = skin.surface.domain();
    let [a, b] = d[0];
    if !skin.closed {
        return Ok(vec![skin.surface.clone()]);
    }
    let span = b - a;
    let mut cuts: Vec<f64> = std::iter::once(a)
        .chain(
            skin.couplings
                .iter()
                .copied()
                .filter(|&u| u > a + 1e-6 * span && u < b - 1e-6 * span),
        )
        .collect();
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|x, y| (*x - *y).abs() <= 1e-6 * span);
    if cuts.len() < 2 {
        cuts.push(a + 0.5 * span);
    }
    let ends: Vec<f64> = cuts.iter().copied().skip(1).chain([b]).collect();
    cuts.iter()
        .zip(&ends)
        .map(|(&lo, &hi)| {
            skin.surface
                .sub_patch([lo, hi], d[1])
                .map_err(|_| SurfError::Degenerate)
        })
        .collect()
}

/// A frame of a guide: where, the unit tangent and a unit normal.
#[derive(Clone, Copy, Debug)]
struct Frame {
    at: DVec3,
    t: DVec3,
    r: DVec3,
}

impl Frame {
    fn matrix(&self) -> DMat3 {
        DMat3::from_cols(self.t, self.r, self.t.cross(self.r))
    }

    /// The motion taking frame `from` to this one.
    fn from(&self, from: &Frame) -> Result<Transform, SurfError> {
        let rot = self.matrix() * from.matrix().transpose();
        Transform::from_parts(rot, self.at - rot * from.at).ok_or(SurfError::Degenerate)
    }
}

/// The rotation-minimizing frames of a tangent-continuous guide at
/// `stations` + 1 stations of each of its curves: `frames[k]` of curve
/// `k`. On a closed guide the twist of one turn is spread along it so the
/// last frame is the first.
fn guide_frames(guide: &Chain, stations: usize) -> Result<Vec<Vec<Frame>>, SurfError> {
    if !guide.smooth() {
        return Err(SurfError::GuideCorner);
    }
    let mut out: Vec<Vec<Frame>> = Vec::with_capacity(guide.curves.len());
    let mut last: Option<Frame> = None;
    for c in &guide.curves {
        let [a, b] = c.domain();
        let mut frames = Vec::with_capacity(stations + 1);
        for i in 0..=stations {
            let s = a + (b - a) * i as f64 / stations as f64;
            let at = c.eval(s);
            let t = c.d1(s).normalize_or_zero();
            if t == DVec3::ZERO {
                return Err(SurfError::Degenerate);
            }
            let f = match last {
                None => Frame {
                    at,
                    t,
                    r: t.any_orthonormal_vector(),
                },
                Some(p) => reflect(&p, at, t),
            };
            frames.push(f);
            last = Some(f);
        }
        out.push(frames);
    }
    if guide.closed {
        let first = out[0][0];
        let end = *out.last().and_then(|f| f.last()).ok_or(SurfError::Empty)?;
        let twist = end.r.cross(first.r).dot(first.t).atan2(end.r.dot(first.r));
        // Spread by the length along the guide (the chords between stations).
        let mut run = vec![0.0];
        let mut prev = first.at;
        for f in out.iter().flatten().skip(1) {
            let l = run[run.len() - 1] + f.at.distance(prev);
            run.push(l);
            prev = f.at;
        }
        let total = run[run.len() - 1].max(tol::LINEAR);
        let mut idx = 0;
        for f in out.iter_mut().flatten() {
            let a = twist * run[idx] / total;
            f.r = (f.r * a.cos() + f.t.cross(f.r) * a.sin()).normalize();
            idx += 1;
        }
    }
    Ok(out)
}

/// The double reflection step (Wang et al.): the frame at `(at, t)` that
/// follows `p` without turning about the tangent.
fn reflect(p: &Frame, at: DVec3, t: DVec3) -> Frame {
    let v1 = at - p.at;
    let c1 = v1.length_squared();
    let (r_l, t_l) = if c1 <= 1e-24 {
        (p.r, p.t)
    } else {
        (
            p.r - (2.0 / c1) * v1.dot(p.r) * v1,
            p.t - (2.0 / c1) * v1.dot(p.t) * v1,
        )
    };
    let v2 = t - t_l;
    let c2 = v2.length_squared();
    let r = if c2 <= 1e-24 {
        r_l
    } else {
        r_l - (2.0 / c2) * v2.dot(r_l) * v2
    };
    // Keep it square to the tangent against rounding.
    let r = (r - r.dot(t) * t).normalize_or_zero();
    Frame {
        at,
        t,
        r: if r == DVec3::ZERO {
            t.any_orthonormal_vector()
        } else {
            r
        },
    }
}

/// The explicit sweep of `profile` along `guide`: the profile as placed,
/// carried by the guide's rotation-minimizing frame from the guide's start.
pub fn sweep_explicit(profile: &Chain, guide: &Chain) -> Result<Solid, SurfError> {
    sweep_explicit_with(profile, guide, &ExplicitOptions::default())
}

/// The circle of `radius` across the frame.
fn ring(f: &Frame, radius: f64) -> Result<Section, SurfError> {
    if !radius.is_finite() || radius <= tol::LINEAR {
        return Err(SurfError::Radius);
    }
    let turn = std::f64::consts::TAU;
    let c = BsplineCurve::circle_arc(f.at, f.r, f.t.cross(f.r), radius, 0.0, turn)?;
    Ok(Section::new(vec![c]))
}

/// The circle sweep of `radius` about `center` (a pipe).
pub fn sweep_circle(center: &Chain, radius: f64) -> Result<Solid, SurfError> {
    stations::swept(true, center.closed, Coupling::Ratio, |n| {
        let row = |fs: &Vec<Frame>| {
            Ok(stations::Row {
                sections: fs
                    .iter()
                    .map(|f| ring(f, radius))
                    .collect::<Result<_, _>>()?,
                // Square to its circles: the ends stay flat when offset.
                along: Some([fs[0].t, fs[fs.len() - 1].t]),
            })
        };
        guide_frames(center, n)?.iter().map(row).collect()
    })
}

/// A pipe whose radius follows a law along `center`: `radius(s)` at the
/// fraction `s` (0 to 1) of the length along the centre line (the chords
/// between the frame stations, as the closed-guide twist is spread). The
/// circles at the stations are exact; between them the skin interpolates,
/// within a thousandth of a millimetre.
/// Every radius must be above zero and finite (`SurfError::Radius`).
pub fn sweep_circle_law(center: &Chain, radius: &dyn Fn(f64) -> f64) -> Result<Solid, SurfError> {
    stations::swept(true, center.closed, Coupling::Ratio, |n| {
        let frames = guide_frames(center, n)?;
        let mut run = Vec::new();
        let mut total = 0.0;
        let mut prev: Option<DVec3> = None;
        for f in frames.iter().flatten() {
            total += prev.map_or(0.0, |p| f.at.distance(p));
            run.push(total);
            prev = Some(f.at);
        }
        let total = total.max(tol::LINEAR);
        let mut k = 0;
        let mut row = |fs: &Vec<Frame>| {
            let sections = (fs.iter())
                .map(|f| {
                    k += 1;
                    ring(f, radius((run[k - 1] / total).clamp(0.0, 1.0)))
                })
                .collect::<Result<_, _>>()?;
            Ok(stations::Row {
                sections,
                along: None,
            })
        };
        frames.iter().map(&mut row).collect()
    })
}

/// `next` turned to follow `prev`: an open chain starts at the end nearer
/// `prev`'s start, a closed one turns the same way about its area.
fn align(prev: &Chain, next: Chain) -> Chain {
    let turn = if next.closed && prev.closed {
        prev.area().dot(next.area()) < 0.0
    } else {
        prev.start().distance(next.end()) < prev.start().distance(next.start())
    };
    if turn {
        next.reversed()
    } else {
        next
    }
}

/// The line sweep between two guides: the ruled surface, each guide's
/// points joined at the same length ratio (corner to corner when both
/// have as many curves).
pub fn sweep_line(guide: &Chain, guide2: &Chain) -> Result<Solid, SurfError> {
    let g2 = align(guide, guide2.clone());
    let coupling = if guide.curves.len() == g2.curves.len() && guide.curves.len() > 1 {
        Coupling::Vertex
    } else {
        Coupling::Ratio
    };
    let mut second = Section::new(g2.curves.clone());
    if g2.closed {
        second = second.with_closing_point(nearest_start(&g2, guide.start()));
    }
    let sections = [Section::new(guide.curves.clone()), second];
    let s = skin(
        &sections,
        &SkinSpec {
            degree: 1,
            ..SkinSpec::default()
        }
        .with_coupling(coupling),
    )?;
    grid_sheet(&[columns(&s)?], s.closed, false)
}

/// The start of the curve of `c` nearest `p`.
fn nearest_start(c: &Chain, p: DVec3) -> DVec3 {
    c.curves
        .iter()
        .map(|x| x.start())
        .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
        .unwrap_or(p)
}

/// A point of a chain at a ratio `s` of its curves (each over the share
/// of the chain's length it has, its parameter spread evenly).
fn at_ratio(c: &Chain, lengths: &[f64], s: f64) -> DVec3 {
    let total: f64 = lengths.iter().sum();
    let mut left = s.clamp(0.0, 1.0) * total;
    for (k, x) in c.curves.iter().enumerate() {
        if left <= lengths[k] || k + 1 == c.curves.len() {
            let [a, b] = x.domain();
            let f = (left / lengths[k].max(tol::LINEAR)).clamp(0.0, 1.0);
            return x.eval(a + (b - a) * f);
        }
        left -= lengths[k];
    }
    c.end()
}

/// The circle sweep through three guides: at every station the arc from
/// the first guide's point through the second's to the third's.
pub fn sweep_three_guides(g1: &Chain, g2: &Chain, g3: &Chain) -> Result<Solid, SurfError> {
    let g2 = align(g1, g2.clone());
    let g3 = align(g1, g3.clone());
    let lengths = |c: &Chain| c.curves.iter().map(|x| x.length()).collect::<Vec<_>>();
    let (l1, l2, l3) = (lengths(g1), lengths(&g2), lengths(&g3));
    let closed = g1.closed && g2.closed && g3.closed;
    let sections = (0..ARC_SECTIONS)
        .map(|i| {
            let s = i as f64 / (ARC_SECTIONS - 1) as f64;
            let a = at_ratio(g1, &l1, s);
            let b = at_ratio(&g2, &l2, s);
            let c = at_ratio(&g3, &l3, s);
            arc_through(a, b, c).map(|x| Section::new(vec![x]))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let s = skin(&sections, &SkinSpec::default())?;
    grid_sheet(&[columns(&s)?], false, closed)
}

/// The circular arc from `a` through `b` to `c`.
fn arc_through(a: DVec3, b: DVec3, c: DVec3) -> Result<BsplineCurve, SurfError> {
    let (ab, ac) = (b - a, c - a);
    let n = ab.cross(ac);
    let nn = n.length_squared();
    let size = ab.length_squared().max(ac.length_squared());
    if nn <= 1e-18 * size * size || size <= tol::LINEAR * tol::LINEAR {
        return Err(SurfError::Collinear);
    }
    // The circumcentre.
    let o =
        a + (ac.length_squared() * n.cross(ab) + ab.length_squared() * ac.cross(n)) / (2.0 * nn);
    let radius = a.distance(o);
    let x = (a - o) / radius;
    let y = n.normalize().cross(x);
    let mut end = (c - o).dot(y).atan2((c - o).dot(x));
    if end <= 0.0 {
        end += std::f64::consts::TAU;
    }
    Ok(BsplineCurve::circle_arc(o, x, y, radius, 0.0, end)?)
}

/// One section of a multi-sections surface.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionInput {
    pub chain: Chain,
    /// A closed section starts at the start of this curve (in the chain's
    /// order); `None`: the curve start nearest the previous section's.
    pub closing: Option<usize>,
    /// Run the section the other way than the automatic direction.
    pub reversed: bool,
}

/// The multi-sections surface through `sections` in order.
pub fn multi_sections(sections: &[SectionInput], coupling: Coupling) -> Result<Solid, SurfError> {
    multi_sections_with(sections, coupling, &MultiOptions::default())
}

/// The sections of a multi-sections surface, aligned and started.
fn skin_sections(sections: &[SectionInput]) -> Result<Vec<Section>, SurfError> {
    if sections.len() < 2 {
        return Err(SurfError::Skin(SkinError::TooFewSections));
    }
    let mut out: Vec<Section> = Vec::with_capacity(sections.len());
    let mut prev: Option<(Chain, DVec3)> = None;
    for (k, s) in sections.iter().enumerate() {
        let mut c = match &prev {
            None => s.chain.clone(),
            Some((p, _)) => align(p, s.chain.clone()),
        };
        if s.reversed {
            c = c.reversed();
        }
        if !c.closed {
            out.push(Section::new(c.curves.clone()));
            prev = Some((c.clone(), c.start()));
            continue;
        }
        let start = match s.closing {
            Some(i) => {
                // Counted in the chain's own order, whatever way it runs now.
                let own = s
                    .chain
                    .curves
                    .get(i)
                    .ok_or(SurfError::Skin(SkinError::ClosingPoint { section: k }))?;
                own.start()
            }
            None => match &prev {
                None => c.start(),
                Some((_, p)) => nearest_start(&c, *p),
            },
        };
        out.push(Section::new(c.curves.clone()).with_closing_point(start));
        prev = Some((c, start));
    }
    Ok(out)
}

/// The Fill of a closed boundary.
pub fn fill(boundary: &Chain) -> Result<Solid, SurfError> {
    if !boundary.closed {
        return Err(SurfError::Open);
    }
    let area = boundary.area();
    let points = boundary.samples(16);
    let centre = points.iter().copied().sum::<DVec3>() / points.len() as f64;
    let size = points
        .iter()
        .map(|p| p.distance(centre))
        .fold(0.0, f64::max);
    if area.length() > 1e-9 * size * size {
        let normal = area.normalize();
        let flat = points
            .iter()
            .all(|p| (*p - centre).dot(normal).abs() <= 10.0 * tol::LINEAR);
        if flat {
            return planar(boundary, centre, normal);
        }
    }
    let sides = four_sides(boundary)?;
    let joined = sides
        .iter()
        .map(|side| {
            let breaks: Vec<f64> = (0..=side.len()).map(|i| i as f64).collect();
            join_chain(side, &breaks, SECTION_JOIN)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let surface = coons(
        &joined[0],
        &joined[2].reversed(),
        &joined[3].reversed(),
        &joined[1],
    )?;
    grid_sheet(&[vec![surface]], false, false)
}

/// The planar face bounded by `boundary` (counter-clockwise about
/// `normal`).
fn planar(boundary: &Chain, centre: DVec3, normal: DVec3) -> Result<Solid, SurfError> {
    let x = normal.any_orthonormal_vector();
    let plane = Plane {
        origin: centre,
        x,
        y: normal.cross(x),
    };
    let mut s = Solid::default();
    let n = boundary.curves.len();
    let vs: Vec<usize> = boundary
        .curves
        .iter()
        .map(|c| s.add_vertex(c.start()))
        .collect();
    let edges: Vec<usize> = boundary
        .curves
        .iter()
        .enumerate()
        .map(|(k, c)| {
            let dom = c.domain();
            s.add_edge(
                Curve::Bspline(Arc::new(c.clone())),
                dom,
                vs[k],
                vs[(k + 1) % n],
                false,
            )
        })
        .collect();
    let face = s.add_face(
        Surface::Plane(plane),
        false,
        vec![edges.iter().map(|&e| CoEdge::fwd(e)).collect()],
    );
    s.add_lump(vec![face]);
    Ok(s.into_sheet())
}

/// The closed boundary cut into four sides, each a run of curves: at its
/// four sharpest corners, the longest side halved while there are fewer.
fn four_sides(boundary: &Chain) -> Result<Vec<Vec<BsplineCurve>>, SurfError> {
    let mut segs = boundary.curves.clone();
    let n = segs.len();
    // Joint j: where curve j starts.
    let mut sharp: Vec<(usize, f64)> = (0..n)
        .map(|j| {
            let a = segs[(j + n - 1) % n].end_tangent().normalize_or_zero();
            let b = segs[j].start_tangent().normalize_or_zero();
            (j, a.angle_between(b))
        })
        .filter(|x| x.1 > TANGENT_BREAK)
        .collect();
    sharp.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut corners: Vec<usize> = sharp.iter().take(4).map(|x| x.0).collect();
    corners.sort_unstable();
    if corners.is_empty() {
        corners.push(0);
    }
    while corners.len() < 4 {
        // The longest side and the point halfway along it.
        let sides = side_ranges(&corners, segs.len());
        let lengths: Vec<f64> = sides
            .iter()
            .map(|r| r.iter().map(|&j| segs[j].length()).sum())
            .collect();
        let q = (0..sides.len())
            .max_by(|&a, &b| lengths[a].total_cmp(&lengths[b]))
            .ok_or(SurfError::Empty)?;
        let mut left = 0.5 * lengths[q];
        let mut cut = None;
        for &j in &sides[q] {
            let l = segs[j].length();
            if left < l {
                cut = Some((j, left / l));
                break;
            }
            left -= l;
        }
        let (j, f) = cut.ok_or(SurfError::Degenerate)?;
        if f <= 1e-6 {
            // The halfway point is a joint already.
            corners.push(j);
        } else if f >= 1.0 - 1e-6 {
            corners.push((j + 1) % segs.len());
        } else {
            let [a, b] = segs[j].domain();
            let t = a + (b - a) * f;
            let lo = segs[j].segment(a, t)?;
            let hi = segs[j].segment(t, b)?;
            segs[j] = lo;
            segs.insert(j + 1, hi);
            for c in corners.iter_mut() {
                if *c > j {
                    *c += 1;
                }
            }
            corners.push(j + 1);
        }
        corners.sort_unstable();
        corners.dedup();
    }
    Ok(side_ranges(&corners, segs.len())
        .into_iter()
        .map(|r| r.into_iter().map(|j| segs[j].clone()).collect())
        .collect())
}

/// The curves of each side between consecutive corners (joint indices,
/// sorted), cyclically.
fn side_ranges(corners: &[usize], n: usize) -> Vec<Vec<usize>> {
    let m = corners.len();
    (0..m)
        .map(|q| {
            let a = corners[q];
            let b = if m == 1 { a + n } else { corners[(q + 1) % m] };
            let len = (b + n - a - 1) % n + 1;
            (0..len).map(|i| (a + i) % n).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::check_sheet;
    use crate::curve::{Circle, Line};

    fn line(a: DVec3, b: DVec3) -> Piece {
        let d = b - a;
        (
            Curve::Line(Line {
                origin: a,
                dir: d.normalize(),
            }),
            [0.0, d.length()],
        )
    }

    fn circle(center: DVec3, normal: DVec3, radius: f64) -> Piece {
        let x = normal.any_orthonormal_vector();
        (
            Curve::Circle(Circle {
                center,
                x,
                y: normal.cross(x),
                radius,
            }),
            [0.0, std::f64::consts::TAU],
        )
    }

    fn square(z: f64, half: f64) -> Vec<Piece> {
        let p = [
            DVec3::new(-half, -half, z),
            DVec3::new(half, -half, z),
            DVec3::new(half, half, z),
            DVec3::new(-half, half, z),
        ];
        // Out of order and one backwards: the chain puts them right.
        vec![
            line(p[0], p[1]),
            line(p[2], p[3]),
            line(p[2], p[1]),
            line(p[3], p[0]),
        ]
    }

    #[test]
    fn pieces_out_of_order_make_one_closed_chain() {
        let c = chain(&square(0.0, 5.0)).unwrap();
        assert_eq!(c.curves.len(), 4);
        assert!(c.closed);
        for w in c.curves.windows(2) {
            assert!(w[0].end().distance(w[1].start()) < 1e-9);
        }
    }

    #[test]
    fn a_pipe_along_an_arc_keeps_its_radius() {
        let arc = (
            Curve::Circle(Circle {
                center: DVec3::ZERO,
                x: DVec3::X,
                y: DVec3::Y,
                radius: 50.0,
            }),
            [0.0, std::f64::consts::FRAC_PI_2],
        );
        let center = chain(&[arc]).unwrap();
        let sheet = sweep_circle(&center, 4.0).unwrap();
        check_sheet(&sheet).unwrap();
        for f in &sheet.faces {
            let Surface::Bspline(s) = &f.surface else {
                panic!("a B-spline face");
            };
            let d = s.domain();
            for i in 0..=8 {
                for j in 0..=8 {
                    let uv = DVec2::new(
                        d[0][0] + (d[0][1] - d[0][0]) * i as f64 / 8.0,
                        d[1][0] + (d[1][1] - d[1][0]) * j as f64 / 8.0,
                    );
                    let p = s.eval(uv);
                    // Distance to the centre arc in the xy plane.
                    let q = DVec3::new(p.x, p.y, 0.0).normalize() * 50.0;
                    assert!((p.distance(q) - 4.0).abs() < 1e-2, "{}", p.distance(q));
                }
            }
        }
    }

    /// A pipe tapering from 6 to 3 along a quarter arc (a bent spout):
    /// the radius follows the law at the stations, within the skin's
    /// interpolation between them; a radius of zero is refused.
    #[test]
    fn a_pipe_with_a_radius_law_follows_it_along_an_arc() {
        let arc = (
            Curve::Circle(Circle {
                center: DVec3::ZERO,
                x: DVec3::X,
                y: DVec3::Y,
                radius: 50.0,
            }),
            [0.0, std::f64::consts::FRAC_PI_2],
        );
        let center = chain(&[arc]).unwrap();
        let law = |s: f64| 6.0 - 3.0 * s;
        let sheet = sweep_circle_law(&center, &law).unwrap();
        check_sheet(&sheet).unwrap();
        for f in &sheet.faces {
            let Surface::Bspline(s) = &f.surface else {
                panic!("a B-spline face");
            };
            let d = s.domain();
            for i in 0..=8 {
                for j in 0..=8 {
                    let uv = DVec2::new(
                        d[0][0] + (d[0][1] - d[0][0]) * i as f64 / 8.0,
                        d[1][0] + (d[1][1] - d[1][0]) * j as f64 / 8.0,
                    );
                    let p = s.eval(uv);
                    let q = DVec3::new(p.x, p.y, 0.0).normalize() * 50.0;
                    // The fraction along the arc, from the angle of q.
                    let t = q.y.atan2(q.x) / std::f64::consts::FRAC_PI_2;
                    let r = law(t.clamp(0.0, 1.0));
                    assert!((p.distance(q) - r).abs() < 2e-2, "{} {r}", p.distance(q));
                }
            }
        }
        let zero = |s: f64| 1.0 - s;
        assert!(matches!(
            sweep_circle_law(&center, &zero),
            Err(SurfError::Radius)
        ));
    }

    #[test]
    fn an_explicit_sweep_of_a_square_along_a_line_is_a_tube_of_four_sides() {
        let profile = chain(&square(0.0, 5.0)).unwrap();
        let guide = chain(&[line(DVec3::ZERO, DVec3::new(0.0, 0.0, 30.0))]).unwrap();
        let sheet = sweep_explicit(&profile, &guide).unwrap();
        check_sheet(&sheet).unwrap();
        let top = sheet
            .vertices
            .iter()
            .filter(|p| (p.z - 30.0).abs() < 1e-6)
            .count();
        assert!(top >= 2);
    }

    #[test]
    fn a_line_sweep_between_two_lines_is_ruled() {
        let a = chain(&[line(DVec3::ZERO, DVec3::new(20.0, 0.0, 0.0))]).unwrap();
        let b = chain(&[line(
            DVec3::new(20.0, 10.0, 5.0),
            DVec3::new(0.0, 10.0, 5.0),
        )])
        .unwrap();
        let sheet = sweep_line(&a, &b).unwrap();
        check_sheet(&sheet).unwrap();
        assert_eq!(sheet.faces.len(), 1);
    }

    #[test]
    fn multi_sections_through_two_circles_is_closed_around() {
        let s = |z: f64, r: f64| SectionInput {
            chain: chain(&[circle(DVec3::new(0.0, 0.0, z), DVec3::Z, r)]).unwrap(),
            closing: None,
            reversed: false,
        };
        let sheet = multi_sections(&[s(0.0, 10.0), s(20.0, 6.0)], Coupling::Ratio).unwrap();
        check_sheet(&sheet).unwrap();
        assert!(sheet.faces.len() >= 2);
    }

    #[test]
    fn a_planar_boundary_fills_with_a_plane_and_a_warped_one_with_a_patch() {
        let flat = fill(&chain(&square(0.0, 5.0)).unwrap()).unwrap();
        check_sheet(&flat).unwrap();
        assert!(matches!(flat.faces[0].surface, Surface::Plane(_)));
        let p = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(10.0, 0.0, 3.0),
            DVec3::new(10.0, 10.0, 0.0),
            DVec3::new(0.0, 10.0, 3.0),
        ];
        let warped = (0..4)
            .map(|i| line(p[i], p[(i + 1) % 4]))
            .collect::<Vec<_>>();
        let sheet = fill(&chain(&warped).unwrap()).unwrap();
        check_sheet(&sheet).unwrap();
        assert!(matches!(sheet.faces[0].surface, Surface::Bspline(_)));
        // A triangle: the longest side halved gives the fourth corner.
        let tri = (0..3)
            .map(|i| line(p[i], p[(i + 1) % 3]))
            .collect::<Vec<_>>();
        check_sheet(&fill(&chain(&tri).unwrap()).unwrap()).unwrap();
    }
}
