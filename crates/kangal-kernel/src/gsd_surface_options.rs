// SPDX-License-Identifier: AGPL-3.0-or-later
//! The options of the swept and filled surfaces (docs/design/surfaces.md):
//! multi-sections guides and tangent supports, the spine and angle law of an
//! explicit sweep, line sweeps with lengths and with a draft direction, and
//! Fill tangent to its supports and through a point.
//!
//! - **Guides.** The skin through the sections is built first; each guide
//!   is then found where it crosses every section, and at stations between
//!   the sections the skin is moved so it passes through every guide: the
//!   gap at each guide spread across the section by a smooth step. The
//!   moved surface is fitted through its points per coupling column, so
//!   the corners of the sections stay corners.
//! - **Tangent supports.** The first (last) section is left along the
//!   skin's own direction laid into the support's tangent plane.
//! - **Spine.** The profile planes are square to the spine (the spine's
//!   rotation-minimizing frame at the point nearest each guide station)
//!   rather than to the guide.
//! - **Fill continuity.** The Coons patch is moved by a Hermite term per
//!   side so it leaves each side along that side's support (the patch's
//!   cross direction laid into the support's tangent plane). The term fades
//!   out over the last 15 % of a side towards its corners, where two
//!   supports may disagree, so the sides stay where they are. A passing
//!   point adds a bump, flat at the boundary, that takes the patch through
//!   it.

use super::*;
use crate::bspline::{skin_with_fields, BsplineError, EndFields};

/// Stations between two sections of a guided multi-sections surface.
const GUIDE_STATIONS: usize = 6;

/// Points along `u` of one fitted column patch (at least: doubled until
/// the patch meets [`FIT_TOLERANCE`]).
const COLUMN_POINTS: usize = 16;

/// Most points along `u` of one fitted column patch.
const MAX_COLUMN_POINTS: usize = 256;

/// How far a fitted patch may stray from the surface it stands for at its
/// stations: a tenth of the distance Join sews within, so the edges of a
/// fitted surface meet the exact curves its neighbours are bounded by.
pub(super) const FIT_TOLERANCE: f64 = 0.1 * crate::sew::MERGE_DISTANCE;

/// Samples of a guide when its crossing with a section is looked for.
const GUIDE_SAMPLES: usize = 96;

/// Points each way of a fitted Fill patch.
const FILL_POINTS: usize = 33;

/// Where a side's continuity term fades out towards its corners.
const FILL_FADE: f64 = 0.15;

/// Options of [`multi_sections_with`].
#[derive(Clone, Debug)]
pub struct MultiOptions {
    /// Curves the surface passes through, each crossing every section.
    pub guides: Vec<Chain>,
    /// The surface leaves the first section tangent to this surface.
    pub start_support: Option<Surface>,
    /// The surface reaches the last section tangent to this surface.
    pub end_support: Option<Surface>,
    /// The curve the rows of the surface are square to; without one the rows
    /// run evenly from section to section.
    pub spine: Option<Chain>,
    /// Points coupled by hand: per coupling one point on every section.
    pub couplings: Vec<Vec<DVec3>>,
    /// Do not stop at the first (last) section: run on along the spine and
    /// the guides.
    pub past_start: bool,
    pub past_end: bool,
    /// How fast the surface leaves the start and the end support: 1 as by
    /// itself, more holds it to the support longer.
    pub tension: [f64; 2],
    /// Per guide the surfaces it lies on: beside it the surface is tangent
    /// to them. A list that ends before a guide leaves that one free.
    pub guide_supports: Vec<Vec<Surface>>,
    /// Beside those guides the surface has the supports' curvature too.
    pub guides_curved: bool,
    /// How far a guide may pass a section (one smoothed within that).
    pub guide_slack: f64,
}

/// The tensions at the ends of a loft that keep its rows in order.
pub const TENSIONS: [f64; 2] = [0.1, 2.5];

impl Default for MultiOptions {
    fn default() -> MultiOptions {
        MultiOptions {
            guides: Vec::new(),
            start_support: None,
            end_support: None,
            spine: None,
            couplings: Vec::new(),
            past_start: false,
            past_end: false,
            tension: [1.0; 2],
            guide_supports: Vec::new(),
            guides_curved: false,
            guide_slack: 0.0,
        }
    }
}

/// How the angle of an explicit sweep runs along the guide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AngleLaw {
    /// The start angle throughout.
    #[default]
    Constant,
    /// From the start angle to the end angle in proportion to the length.
    Linear,
    /// From the start angle to the end angle by a smooth step (flat at
    /// both ends).
    SType,
}

impl AngleLaw {
    /// The angle at the run fraction `s` in `[0, 1]`.
    pub fn at(self, start: f64, end: f64, s: f64) -> f64 {
        let s = s.clamp(0.0, 1.0);
        match self {
            AngleLaw::Constant => start,
            AngleLaw::Linear => start + (end - start) * s,
            AngleLaw::SType => start + (end - start) * s * s * (3.0 - 2.0 * s),
        }
    }
}

/// Options of [`sweep_explicit_with`].
#[derive(Clone, Debug, Default)]
pub struct ExplicitOptions {
    /// The profile planes are square to this curve instead of the guide.
    pub spine: Option<Chain>,
    /// The profile turned about the guide (radians), by `law` from `angle`
    /// to `angle_end`.
    pub angle: f64,
    pub angle_end: f64,
    pub law: AngleLaw,
    /// A closed profile with corners gives a face for each of its curves; else
    /// the sheet is cut in two wherever the corners are.
    pub by_curve: bool,
}

/// Options of [`fill_with`].
#[derive(Clone, Debug, Default)]
pub struct FillOptions {
    /// Surfaces the boundary lies on; the fill leaves each side tangent to
    /// the support that side lies on (sides on none: position only): across
    /// the boundary in the support's tangent plane, at right angles to it.
    pub supports: Vec<Surface>,
    /// Per support (by index; missing or empty: none), points of the
    /// support's face, its edges' samples say: the fill leaves the boundary
    /// on the side away from them, continuing the face. Without them, on
    /// the side the plain fill leaves towards (then the boundary's centre).
    pub support_points: Vec<Vec<DVec3>>,
    /// A point the fill passes through.
    pub passing: Option<DVec3>,
}

/// The patch through `f` over `u` in `[a, b]` and the given `vs`, fitted
/// per column along `v` with degree `degree_v` then along `u`: two patches
/// fitted over the same `vs` share their common column exactly. The points
/// along `u` start at [`COLUMN_POINTS`] and are doubled until the patch is
/// within [`FIT_TOLERANCE`] of `f` halfway between them on every station
/// (a section's edge, a rational circle say, then meets the exact curve).
fn fitted_patch(
    f: &dyn Fn(f64, f64) -> DVec3,
    [a, b]: [f64; 2],
    vs: &[f64],
    degree_v: usize,
) -> Result<BsplineSurface, SurfError> {
    let mut n = COLUMN_POINTS;
    loop {
        let up: Vec<f64> = (0..n)
            .map(|i| a + (b - a) * i as f64 / (n - 1) as f64)
            .collect();
        let patch = fitted_grid(f, &up, vs, degree_v)?;
        if n >= MAX_COLUMN_POINTS {
            return Ok(patch);
        }
        let strays = up.windows(2).any(|w| {
            let u = 0.5 * (w[0] + w[1]);
            vs.iter()
                .any(|&v| patch.eval(DVec2::new(u, v)).distance(f(u, v)) > FIT_TOLERANCE)
        });
        if !strays {
            return Ok(patch);
        }
        n = (2 * n - 1).min(MAX_COLUMN_POINTS);
    }
}

/// The patch through `f` at `up × vp`.
pub(crate) fn fitted_grid(
    f: &dyn Fn(f64, f64) -> DVec3,
    up: &[f64],
    vp: &[f64],
    degree_v: usize,
) -> Result<BsplineSurface, SurfError> {
    grid_by(
        f,
        up,
        vp,
        &|pts| BsplineCurve::interpolate_at(pts, up, 3, false),
        &|pts| BsplineCurve::interpolate_at(pts, vp, degree_v, false),
    )
}

/// The bicubic patch through `f` at `up × vp` with its knots at the nodes
/// ([`BsplineCurve::interpolate_on_nodes`]): a cubic surface with its knots
/// among them is met exactly.
pub(crate) fn node_grid(
    f: &dyn Fn(f64, f64) -> DVec3,
    up: &[f64],
    vp: &[f64],
) -> Result<BsplineSurface, SurfError> {
    grid_by(
        f,
        up,
        vp,
        &|pts| BsplineCurve::interpolate_on_nodes(pts, up),
        &|pts| BsplineCurve::interpolate_on_nodes(pts, vp),
    )
}

/// The patch of degree 5 through `f` at `up × vp`: for a smooth target, which
/// it meets with far fewer spans than a cubic one.
pub(crate) fn quintic_grid(
    f: &dyn Fn(f64, f64) -> DVec3,
    up: &[f64],
    vp: &[f64],
) -> Result<BsplineSurface, SurfError> {
    grid_by(
        f,
        up,
        vp,
        &|pts| BsplineCurve::interpolate_at(pts, up, 5, false),
        &|pts| BsplineCurve::interpolate_at(pts, vp, 5, false),
    )
}

type Through<'a> = &'a dyn Fn(&[DVec3]) -> Result<BsplineCurve, BsplineError>;

fn grid_by(
    f: &dyn Fn(f64, f64) -> DVec3,
    up: &[f64],
    vp: &[f64],
    along_u: Through<'_>,
    along_v: Through<'_>,
) -> Result<BsplineSurface, SurfError> {
    let cols = up
        .iter()
        .map(|&u| {
            let pts: Vec<DVec3> = vp.iter().map(|&v| f(u, v)).collect();
            along_v(&pts)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let n_v = cols[0].points().len();
    let rows = (0..n_v)
        .map(|j| {
            let pts: Vec<DVec3> = cols.iter().map(|c| c.points()[j]).collect();
            along_u(&pts)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let n_u = rows[0].points().len();
    let mut pts = Vec::with_capacity(n_u * n_v);
    for i in 0..n_u {
        for r in &rows {
            pts.push(r.points()[i]);
        }
    }
    BsplineSurface::new(
        [rows[0].degree(), cols[0].degree()],
        [rows[0].knots().to_vec(), cols[0].knots().to_vec()],
        [n_u, n_v],
        pts,
        None,
    )
    .map_err(|_| SurfError::Degenerate)
}

/// The `u` ranges of the columns of a skin: cut at every coupling row
/// (corners stay corners when the columns are fitted), a closed one in two
/// at least; ranges of a closed skin may run past its end (wrap around).
pub(super) fn column_ranges(skin: &Skin) -> Vec<[f64; 2]> {
    let [a, b] = skin.surface.domain()[0];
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
    if skin.closed && cuts.len() < 2 {
        cuts.push(a + 0.5 * span);
    }
    let ends: Vec<f64> = cuts.iter().copied().skip(1).chain([b]).collect();
    cuts.iter().zip(&ends).map(|(&lo, &hi)| [lo, hi]).collect()
}

/// A point of a chain at the chain parameter `tau` (curve `k` over
/// `[k, k + 1]`).
pub(super) fn chain_at(c: &Chain, tau: f64) -> DVec3 {
    let n = c.curves.len();
    let k = (tau.floor().max(0.0) as usize).min(n - 1);
    let x = &c.curves[k];
    let [a, b] = x.domain();
    x.eval(a + (b - a) * (tau - k as f64).clamp(0.0, 1.0))
}

/// The tangent of a chain at `tau`.
pub(super) fn chain_tangent(c: &Chain, tau: f64) -> DVec3 {
    let n = c.curves.len();
    let k = (tau.floor().max(0.0) as usize).min(n - 1);
    let x = &c.curves[k];
    let [a, b] = x.domain();
    x.d1(a + (b - a) * (tau - k as f64).clamp(0.0, 1.0))
        .normalize_or_zero()
}

/// The chain parameter of the point of `guide` nearest `curve`, and that
/// distance: the nearest of [`GUIDE_SAMPLES`] samples a curve, refined by
/// golden-section search.
pub(super) fn crossing(guide: &Chain, curve: &BsplineCurve) -> (f64, f64) {
    let n = guide.curves.len();
    let m = GUIDE_SAMPLES * n;
    let dist = |tau: f64| {
        let p = chain_at(guide, tau);
        curve.closest(p).1.distance(p)
    };
    let step = n as f64 / m as f64;
    let (mut best, mut at) = (f64::INFINITY, 0.0);
    for i in 0..=m {
        let tau = i as f64 * step;
        let d = dist(tau);
        if d < best {
            best = d;
            at = tau;
        }
    }
    let (mut lo, mut hi) = ((at - step).max(0.0), (at + step).min(n as f64));
    let g = 0.5 * (5f64.sqrt() - 1.0);
    for _ in 0..60 {
        let x1 = hi - g * (hi - lo);
        let x2 = lo + g * (hi - lo);
        if dist(x1) < dist(x2) {
            hi = x2;
        } else {
            lo = x1;
        }
    }
    let tau = 0.5 * (lo + hi);
    (tau, dist(tau))
}

/// The direction field laying a direction into the tangent plane of `s`
/// at the point nearest.
fn lay(s: &Surface) -> impl Fn(DVec3, DVec3) -> DVec3 + '_ {
    move |at: DVec3, dir: DVec3| {
        let (uv, _) = s.closest(at);
        let n = s.normal(uv).normalize_or_zero();
        dir - dir.dot(n) * n
    }
}

/// The multi-sections surface through `sections` in order, through the
/// guides and tangent to the end supports of `opts`.
pub fn multi_sections_with(
    sections: &[SectionInput],
    coupling: Coupling,
    opts: &MultiOptions,
) -> Result<Solid, SurfError> {
    multi_sections_curved(sections, coupling, opts, [false; 2])
}

/// [`multi_sections_with`]; at each end that is `curved` the surface leaves
/// its support with the same curvature too, not only tangent to it. An end
/// without a support has nothing to follow.
pub fn multi_sections_curved(
    sections: &[SectionInput],
    coupling: Coupling,
    opts: &MultiOptions,
    curved: [bool; 2],
) -> Result<Solid, SurfError> {
    let out = skin_sections(sections)?;
    let start = opts.start_support.as_ref().map(lay);
    let end = opts.end_support.as_ref().map(lay);
    let fields = EndFields {
        start: start.as_ref().map(|f| f as &dyn Fn(DVec3, DVec3) -> DVec3),
        end: end.as_ref().map(|f| f as &dyn Fn(DVec3, DVec3) -> DVec3),
    };
    let s = skin_with_fields(&out, &SkinSpec::default().with_coupling(coupling), &fields)?;
    let supported = opts.start_support.is_some() || opts.end_support.is_some();
    let pulled = [&opts.start_support, &opts.end_support]
        .into_iter()
        .zip(opts.tension)
        .any(|(support, t)| support.is_some() && t != 1.0);
    if pulled
        && opts
            .tension
            .iter()
            .any(|t| !(TENSIONS[0]..=TENSIONS[1]).contains(t))
    {
        return Err(SurfError::Tension);
    }
    let bent =
        (curved[0] && opts.start_support.is_some()) || (curved[1] && opts.end_support.is_some());
    if opts.spine.is_some()
        || opts.past_start
        || opts.past_end
        || !opts.couplings.is_empty()
        || bent
        || pulled
        || opts.guide_slack > 0.0
        || opts.guide_supports.iter().any(|s| !s.is_empty())
        || (supported && !opts.guides.is_empty())
    {
        return multi_spine::along_spine(&s, opts, curved);
    }
    if opts.guides.is_empty() && multi_ends::tangent(&s, opts) {
        return grid_sheet(&[columns(&s)?], s.closed, false);
    }
    if opts.guides.is_empty() {
        return multi_spine::along_spine(&s, opts, curved);
    }
    guided(&s, &opts.guides)
}

/// A guide's crossings: per section its chain parameter and the skin's
/// `u` there.
struct Crossings {
    guide: Chain,
    tau: Vec<f64>,
    u: Vec<f64>,
}

/// The skin `s` moved through `guides`.
fn guided(s: &Skin, guides: &[Chain]) -> Result<Solid, SurfError> {
    let surf = &s.surface;
    let [ua, ub] = surf.domain()[0];
    let period = ub - ua;
    let isos = s
        .sections
        .iter()
        .map(|&v| surf.iso(1, v))
        .collect::<Result<Vec<_>, _>>()?;
    let (lo, hi) = surf.bbox();
    let size = lo.distance(hi);
    let reach = 1e-3 + 1e-4 * size;
    let mut found = Vec::with_capacity(guides.len());
    for (g, guide) in guides.iter().enumerate() {
        let mut guide = guide.clone();
        let mut cross = Vec::with_capacity(isos.len());
        for (k, iso) in isos.iter().enumerate() {
            let (tau, d) = crossing(&guide, iso);
            if d > reach {
                return Err(SurfError::GuideMiss {
                    guide: g,
                    section: k,
                });
            }
            cross.push(tau);
        }
        // Run the guide from the first section to the last.
        if cross[cross.len() - 1] < cross[0] {
            let n = guide.curves.len() as f64;
            guide = guide.reversed();
            cross.iter_mut().for_each(|t| *t = n - *t);
        }
        if cross.windows(2).any(|w| w[1] <= w[0]) {
            return Err(SurfError::GuideMiss {
                guide: g,
                section: 1,
            });
        }
        let u = cross
            .iter()
            .zip(&isos)
            .map(|(&tau, iso)| iso.closest(chain_at(&guide, tau)).0)
            .collect();
        found.push(Crossings {
            guide,
            tau: cross,
            u,
        });
    }
    // The stations in v.
    let mut vs = Vec::new();
    for w in s.sections.windows(2) {
        for j in 0..GUIDE_STATIONS {
            vs.push(w[0] + (w[1] - w[0]) * j as f64 / GUIDE_STATIONS as f64);
        }
    }
    vs.push(s.sections[s.sections.len() - 1]);
    let closed = s.closed;
    let wrap = |u: f64| {
        if closed {
            ua + (u - ua).rem_euclid(period)
        } else {
            u.clamp(ua, ub)
        }
    };
    let sections = &s.sections;
    // The gap at every guide at `v`, with the guide's `u` there.
    let gaps = |v: f64| -> Vec<(f64, DVec3)> {
        let k = sections
            .windows(2)
            .position(|w| v <= w[1])
            .unwrap_or(sections.len() - 2);
        let w = ((v - sections[k]) / (sections[k + 1] - sections[k])).clamp(0.0, 1.0);
        let mut out: Vec<(f64, DVec3)> = found
            .iter()
            .map(|c| {
                let tau = c.tau[k] + (c.tau[k + 1] - c.tau[k]) * w;
                let mut du = c.u[k + 1] - c.u[k];
                if closed {
                    du -= period * (du / period).round();
                }
                let u = wrap(c.u[k] + du * w);
                let gap = chain_at(&c.guide, tau) - surf.eval(DVec2::new(u, v));
                (u, gap)
            })
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    };
    let f = |u: f64, v: f64| {
        let u = wrap(u);
        surf.eval(DVec2::new(u, v)) + multi_spine::spread(u, &gaps(v), [ua, ub], closed)
    };
    let patches = column_ranges(s)
        .into_iter()
        .map(|r| fitted_patch(&f, r, &vs, 3))
        .collect::<Result<Vec<_>, _>>()?;
    grid_sheet(&[patches], closed, false)
}

/// The explicit sweep of `profile` along `guide` with the spine and the
/// angle law of `opts`.
pub fn sweep_explicit_with(
    profile: &Chain,
    guide: &Chain,
    opts: &ExplicitOptions,
) -> Result<Solid, SurfError> {
    // All sections are the profile itself, so coupling them at the joints moves
    // nothing: it only says where the sheet is cut.
    let coupling = if opts.by_curve && profile.closed && !profile.smooth() {
        Coupling::Vertex
    } else {
        Coupling::Ratio
    };
    stations::swept(profile.closed, guide.closed, coupling, |n| {
        let (reference, frames) = carrying_frames(guide, opts, n)?;
        let carried = |f: &Frame| {
            let m = f.from(&reference)?;
            Ok(Section::new(
                profile.curves.iter().map(|c| c.transformed(&m)).collect(),
            ))
        };
        let row = |fs: &Vec<Frame>| {
            Ok(stations::Row {
                sections: fs.iter().map(carried).collect::<Result<_, SurfError>>()?,
                along: None,
            })
        };
        frames.iter().map(row).collect()
    })
}

/// The frames that carry the profile of an explicit sweep at `stations` + 1
/// stations of each guide curve, and the frame the profile is placed against.
fn carrying_frames(
    guide: &Chain,
    opts: &ExplicitOptions,
    stations: usize,
) -> Result<(Frame, Vec<Vec<Frame>>), SurfError> {
    let mut frames = guide_frames(guide, stations)?;
    if let Some(spine) = &opts.spine {
        let along = guide_frames(spine, stations)?;
        let flat: Vec<Frame> = along.into_iter().flatten().collect();
        for f in frames.iter_mut().flatten() {
            let (k, t, _) = spine
                .curves
                .iter()
                .enumerate()
                .map(|(k, c)| {
                    let (t, p) = c.closest(f.at);
                    (k, t, p.distance(f.at))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2))
                .ok_or(SurfError::Empty)?;
            let tan = spine.curves[k].d1(t).normalize_or_zero();
            if tan == DVec3::ZERO {
                return Err(SurfError::Degenerate);
            }
            let at = spine.curves[k].eval(t);
            let near = flat
                .iter()
                .min_by(|a, b| a.at.distance(at).total_cmp(&b.at.distance(at)))
                .ok_or(SurfError::Empty)?;
            let r = (near.r - near.r.dot(tan) * tan).normalize_or_zero();
            f.t = tan;
            f.r = if r == DVec3::ZERO {
                tan.any_orthonormal_vector()
            } else {
                r
            };
        }
    }
    // The profile stays as placed against the unturned first frame.
    let reference = frames[0][0];
    let turns = opts.angle != 0.0 || (opts.law != AngleLaw::Constant && opts.angle_end != 0.0);
    if turns {
        // The run fraction of every station, by the chords between them.
        let mut run = vec![0.0];
        let all: Vec<DVec3> = frames.iter().flatten().map(|f| f.at).collect();
        for w in all.windows(2) {
            run.push(run[run.len() - 1] + w[0].distance(w[1]));
        }
        let total = run[run.len() - 1].max(tol::LINEAR);
        let mut idx = 0;
        for f in frames.iter_mut().flatten() {
            let a = opts.law.at(opts.angle, opts.angle_end, run[idx] / total);
            f.r = (f.r * a.cos() + f.t.cross(f.r) * a.sin()).normalize();
            idx += 1;
        }
    }
    Ok((reference, frames))
}

/// The line sweep between two guides with its rulings run on past the
/// first guide by `length1` and past the second by `length2`.
pub fn sweep_line_with(
    guide: &Chain,
    guide2: &Chain,
    length1: f64,
    length2: f64,
) -> Result<Solid, SurfError> {
    if length1 == 0.0 && length2 == 0.0 {
        return sweep_line(guide, guide2);
    }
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
    let surf = &s.surface;
    let [ua, ub] = surf.domain()[0];
    let [va, vb] = surf.domain()[1];
    let period = ub - ua;
    let closed = s.closed;
    let f = |u: f64, v: f64| {
        let u = if closed {
            ua + (u - ua).rem_euclid(period)
        } else {
            u
        };
        let a = surf.eval(DVec2::new(u, va));
        let b = surf.eval(DVec2::new(u, vb));
        let d = (b - a).normalize_or_zero();
        if v <= 0.5 {
            a - length1 * d
        } else {
            b + length2 * d
        }
    };
    let patches = column_ranges(&s)
        .into_iter()
        .map(|r| fitted_patch(&f, r, &[0.0, 1.0], 1))
        .collect::<Result<Vec<_>, _>>()?;
    grid_sheet(&[patches], closed, false)
}

/// The line sweep with a draft direction: from every point of `guide` a
/// ruling at `angle` to `direction` (turned about the guide's tangent, in
/// the plane square to it), `length1` on one side and `length2` on the
/// other. The guide must be tangent continuous.
pub fn sweep_draft(
    guide: &Chain,
    direction: DVec3,
    angle: f64,
    length1: f64,
    length2: f64,
) -> Result<Solid, SurfError> {
    if length1 == 0.0 && length2 == 0.0 {
        return Err(SurfError::Length);
    }
    if !guide.smooth() {
        return Err(SurfError::GuideCorner);
    }
    let dir = direction.normalize_or_zero();
    if dir == DVec3::ZERO {
        return Err(SurfError::Degenerate);
    }
    let ruling = |tau: f64| -> Result<DVec3, SurfError> {
        let t = chain_tangent(guide, tau);
        let n = (dir - dir.dot(t) * t).normalize_or_zero();
        if n == DVec3::ZERO || dir.dot(t).abs() > 1.0 - 1e-9 {
            return Err(SurfError::DraftAlong);
        }
        let b = t.cross(n);
        Ok(n * angle.cos() + b * angle.sin())
    };
    // Every guide curve one patch (a closed guide of one curve in two).
    let n = guide.curves.len();
    let mut ranges: Vec<[f64; 2]> = (0..n).map(|k| [k as f64, k as f64 + 1.0]).collect();
    if guide.closed && n == 1 {
        ranges = vec![[0.0, 0.5], [0.5, 1.0]];
    }
    for r in &ranges {
        for i in 0..COLUMN_POINTS {
            ruling(r[0] + (r[1] - r[0]) * i as f64 / (COLUMN_POINTS - 1) as f64)?;
        }
    }
    let f = |tau: f64, v: f64| {
        let p = chain_at(guide, tau);
        let d = ruling(tau).unwrap_or(DVec3::ZERO);
        if v <= 0.5 {
            p + length1 * d
        } else {
            p - length2 * d
        }
    };
    let patches = ranges
        .into_iter()
        .map(|r| fitted_patch(&f, r, &[0.0, 1.0], 1))
        .collect::<Result<Vec<_>, _>>()?;
    grid_sheet(&[patches], guide.closed, false)
}

/// `x²(3 − 2x)` on `[0, 1]`: 0 and flat at 0, 1 and flat at 1.
fn smoothstep(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The Fill of a closed boundary tangent to its supports and through a
/// passing point (see the module documentation); without either, [`fill`].
pub fn fill_with(boundary: &Chain, opts: &FillOptions) -> Result<Solid, SurfError> {
    if opts.supports.is_empty() && opts.passing.is_none() {
        return fill(boundary);
    }
    if !boundary.closed {
        return Err(SurfError::Open);
    }
    let sides = four_sides(boundary)?;
    let joined = sides
        .iter()
        .map(|side| {
            let breaks: Vec<f64> = (0..=side.len()).map(|i| i as f64).collect();
            join_chain(side, &breaks, SECTION_JOIN)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let c = coons(
        &joined[0],
        &joined[2].reversed(),
        &joined[3].reversed(),
        &joined[1],
    )?;
    let [[ua, ub], [va, vb]] = c.domain();
    let (lo, hi) = c.bbox();
    let reach = 1e-3 + 1e-4 * lo.distance(hi);
    let size = lo.distance(hi);
    // The support a boundary point lies on (its index).
    let support = |p: DVec3| {
        opts.supports
            .iter()
            .enumerate()
            .map(|(i, s)| (i, s.distance(p)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    };
    // The centre of each support's face points, and of the boundary.
    let mean = |pts: &[DVec3]| pts.iter().copied().sum::<DVec3>() / pts.len().max(1) as f64;
    let material: Vec<Option<DVec3>> = (0..opts.supports.len())
        .map(|i| match opts.support_points.get(i) {
            Some(pts) if !pts.is_empty() => Some(mean(pts)),
            _ => None,
        })
        .collect();
    let rim: Vec<DVec3> = (0..16)
        .flat_map(|k| {
            let x = k as f64 / 16.0;
            [
                c.eval(DVec2::new(ua + (ub - ua) * x, va)),
                c.eval(DVec2::new(ua + (ub - ua) * x, vb)),
                c.eval(DVec2::new(ua, va + (vb - va) * x)),
                c.eval(DVec2::new(ub, va + (vb - va) * x)),
            ]
        })
        .collect();
    let centre = mean(&rim);
    // How much the inward cross direction `d` at the boundary point `p`,
    // where the boundary runs along `t`, must change to be tangent to the
    // support there: across the boundary in the support's tangent plane,
    // as fast as before, on the side away from the support's face (else
    // the side `d` leaves towards, else the boundary's centre). Zero off
    // the supports.
    let change = |p: DVec3, t: DVec3, d: DVec3| {
        let Some(i) = support(p) else {
            return DVec3::ZERO;
        };
        let s = &opts.supports[i];
        let (uv, _) = s.closest(p);
        let n = s.normal(uv).normalize_or_zero();
        let Some(b) = n.cross(t).try_normalize() else {
            return -d.dot(n) * n;
        };
        let small = 1e-6 * size.max(1.0);
        let side = [
            material[i].map_or(0.0, |m| (p - m).dot(b)),
            d.dot(b),
            (centre - p).dot(b),
        ]
        .into_iter()
        .find(|x| x.abs() > small * d.length().max(1.0))
        .unwrap_or(1.0);
        b * side.signum() * d.length() - d
    };
    let h = |x: f64| x * (1.0 - x) * (1.0 - x);
    let fade = |x: f64| smoothstep(x / FILL_FADE) * smoothstep((1.0 - x) / FILL_FADE);
    let tangent = |u: f64, v: f64| -> DVec3 {
        let (su, sv) = ((u - ua) / (ub - ua), (v - va) / (vb - va));
        let (du, dv) = (ub - ua, vb - va);
        let mut out = c.eval(DVec2::new(u, v));
        // v = va and v = vb: the cross direction is ±∂/∂v (inwards).
        for (edge, s, sign) in [(va, sv, 1.0), (vb, 1.0 - sv, -1.0)] {
            let at = DVec2::new(u, edge);
            let [d_u, d_v] = c.d1(at);
            let delta = change(c.eval(at), d_u, sign * d_v);
            out += delta * dv * h(s) * fade(su);
        }
        for (edge, s, sign) in [(ua, su, 1.0), (ub, 1.0 - su, -1.0)] {
            let at = DVec2::new(edge, v);
            let [d_u, d_v] = c.d1(at);
            let delta = change(c.eval(at), d_v, sign * d_u);
            out += delta * du * h(s) * fade(sv);
        }
        out
    };
    // Evenly spaced, with one more point a tenth of a step inside each end:
    // the fit then leaves the boundary in the cross direction asked for.
    let grid = |a: f64, b: f64| -> Vec<f64> {
        let step = (b - a) / (FILL_POINTS - 1) as f64;
        let mut out: Vec<f64> = (0..FILL_POINTS).map(|i| a + step * i as f64).collect();
        out.insert(1, a + 0.1 * step);
        out.insert(out.len() - 1, b - 0.1 * step);
        out
    };
    let up = grid(ua, ub);
    let vp = grid(va, vb);
    let mut surface = fitted_grid(&tangent, &up, &vp, 3)?;
    if let Some(p) = opts.passing {
        let uv = surface.project(p);
        let (u0, v0) = (
            ((uv.x - ua) / (ub - ua)).clamp(0.05, 0.95),
            ((uv.y - va) / (vb - va)).clamp(0.05, 0.95),
        );
        let at = DVec2::new(ua + u0 * (ub - ua), va + v0 * (vb - va));
        let gap = p - surface.eval(at);
        let bump = |x: f64, x0: f64| {
            if x <= x0 {
                smoothstep(x / x0)
            } else {
                smoothstep((1.0 - x) / (1.0 - x0))
            }
        };
        let base = surface.clone();
        let through = |u: f64, v: f64| {
            let (su, sv) = ((u - ua) / (ub - ua), (v - va) / (vb - va));
            base.eval(DVec2::new(u, v)) + gap * bump(su, u0) * bump(sv, v0)
        };
        // The bump's peak among the fitted points, so the fit passes it.
        let mut up = up.clone();
        let mut vp = vp.clone();
        for (list, x) in [(&mut up, at.x), (&mut vp, at.y)] {
            // The nearest inner point moves there (the order holds).
            let near = (1..list.len() - 1)
                .min_by(|&i, &j| (list[i] - x).abs().total_cmp(&(list[j] - x).abs()))
                .unwrap_or(1);
            list[near] = x;
        }
        surface = fitted_grid(&through, &up, &vp, 3)?;
    }
    // The fit meets the boundary only at its points: its sides are moved
    // onto the boundary curves, so the fill's edges are the boundary and
    // a Join with the elements it was built from is exact.
    let on_rim = |p: DVec3| {
        joined
            .iter()
            .map(|r| r.closest(p).1)
            .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
            .unwrap_or(p)
    };
    for dir in 0..2 {
        for end in [false, true] {
            if let Some(snapped) =
                surface.snap_side(crate::bspline::PatchSide { dir, end }, &on_rim)
            {
                surface = snapped.surface;
            }
        }
    }
    grid_sheet(&[vec![surface]], false, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::check_sheet;
    use crate::curve::Line;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

    fn line(a: DVec3, b: DVec3) -> BsplineCurve {
        let d = b - a;
        to_bspline(&(
            Curve::Line(Line {
                origin: a,
                dir: d.normalize(),
            }),
            [0.0, d.length()],
        ))
        .unwrap()
    }

    fn open(curves: Vec<BsplineCurve>) -> Chain {
        Chain {
            curves,
            closed: false,
        }
    }

    fn square(z: f64, half: f64) -> Chain {
        let p = [
            DVec3::new(-half, -half, z),
            DVec3::new(half, -half, z),
            DVec3::new(half, half, z),
            DVec3::new(-half, half, z),
        ];
        Chain {
            curves: (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect(),
            closed: true,
        }
    }

    fn section(chain: Chain) -> SectionInput {
        SectionInput {
            chain,
            closing: None,
            reversed: false,
        }
    }

    fn vertices(s: &Solid) -> Vec<DVec3> {
        s.vertices.clone()
    }

    #[test]
    fn a_guide_pulls_a_multi_sections_surface_through_it() {
        // Two straight sections; a bowed guide through their first ends.
        let a = open(vec![line(DVec3::ZERO, DVec3::new(10.0, 0.0, 0.0))]);
        let b = open(vec![line(
            DVec3::new(0.0, 0.0, 20.0),
            DVec3::new(10.0, 0.0, 20.0),
        )]);
        let arc = BsplineCurve::circle_arc(
            DVec3::new(10.0, 0.0, 10.0),
            DVec3::new(0.0, 0.0, -1.0),
            DVec3::new(0.0, -1.0, 0.0),
            10.0,
            0.0,
            std::f64::consts::PI,
        )
        .unwrap();
        // The arc from (10,0,0) bulging to y = -10 and back to (10,0,20).
        let guide = open(vec![arc]);
        let opts = MultiOptions {
            guides: vec![guide.clone()],
            ..MultiOptions::default()
        };
        let s = multi_sections_with(&[section(a), section(b)], Coupling::Ratio, &opts).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        let face = &s.faces[0].surface;
        let mid = chain_at(&guide, 0.5);
        assert!(face.distance(mid) < 1e-2, "through the guide");
    }

    #[test]
    fn a_tangent_support_turns_the_start_of_a_skin() {
        let opts = MultiOptions {
            start_support: Some(Surface::Plane(Plane {
                origin: DVec3::ZERO,
                x: DVec3::X,
                y: DVec3::Y,
            })),
            ..MultiOptions::default()
        };
        let s = multi_sections_with(
            &[section(square(0.0, 10.0)), section(square(20.0, 4.0))],
            Coupling::Vertex,
            &opts,
        )
        .unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        // It leaves the bottom square in the square's plane.
        for f in &s.faces {
            let Surface::Bspline(b) = &f.surface else {
                panic!("a B-spline patch");
            };
            let [[u0, u1], [v0, _]] = b.domain();
            let d = b.d1(DVec2::new(0.5 * (u0 + u1), v0))[1];
            assert!(d.z.abs() < 1e-6 * d.length(), "in the plane: {d}");
        }
    }

    #[test]
    fn an_explicit_sweep_turns_by_its_angle_law() {
        let profile = open(vec![line(DVec3::ZERO, DVec3::new(5.0, 0.0, 0.0))]);
        let guide = open(vec![line(DVec3::ZERO, DVec3::new(0.0, 0.0, 30.0))]);
        let opts = ExplicitOptions {
            angle: 0.0,
            angle_end: std::f64::consts::FRAC_PI_2,
            law: AngleLaw::Linear,
            ..ExplicitOptions::default()
        };
        let s = sweep_explicit_with(&profile, &guide, &opts).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        // The far end of the profile has turned a quarter about z.
        let top: Vec<DVec3> = vertices(&s)
            .into_iter()
            .filter(|p| (p.z - 30.0).abs() < 1e-6 && p.length() > 30.1)
            .collect();
        assert!(top
            .iter()
            .all(|p| p.x.abs() < 1e-6 && (p.y.abs() - 5.0).abs() < 1e-6));
        assert_eq!(AngleLaw::SType.at(0.0, 1.0, 0.5), 0.5);
    }

    #[test]
    fn line_sweeps_with_lengths_and_with_a_draft() {
        let a = open(vec![line(DVec3::ZERO, DVec3::new(20.0, 0.0, 0.0))]);
        let b = open(vec![line(
            DVec3::new(0.0, 10.0, 0.0),
            DVec3::new(20.0, 10.0, 0.0),
        )]);
        let s = sweep_line_with(&a, &b, 2.0, 3.0).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        let ys: Vec<f64> = vertices(&s).iter().map(|p| p.y).collect();
        assert!(ys.iter().any(|y| (y + 2.0).abs() < 1e-6));
        assert!(ys.iter().any(|y| (y - 13.0).abs() < 1e-6));
        let d = sweep_draft(&a, DVec3::Z, 0.0, 5.0, 0.0).unwrap();
        assert_eq!(check_sheet(&d), Ok(()));
        assert!(vertices(&d).iter().any(|p| (p.z - 5.0).abs() < 1e-6));
        assert_eq!(
            sweep_draft(&a, DVec3::X, 0.0, 5.0, 0.0).err(),
            Some(SurfError::DraftAlong)
        );
    }

    #[test]
    fn a_fill_tangent_to_a_cylinder_caps_it_with_a_dome() {
        // The top circle (R20, 10 up) of a cylinder, in four arcs, filled
        // tangent to the cylinder whose face lies below it.
        let (r, top) = (20.0, 10.0);
        let arc = |a: f64| {
            to_bspline(&(
                Curve::Circle(crate::curve::Circle {
                    center: DVec3::new(0.0, 0.0, top),
                    x: DVec3::X,
                    y: DVec3::Y,
                    radius: r,
                }),
                [a, a + FRAC_PI_2],
            ))
            .unwrap()
        };
        let boundary = Chain {
            curves: (0..4).map(|k| arc(k as f64 * FRAC_PI_2)).collect(),
            closed: true,
        };
        let frame = crate::geom::Frame {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
            z: DVec3::Z,
        };
        let face: Vec<DVec3> = (0..8)
            .flat_map(|k| {
                let (s, c) = (k as f64 * FRAC_PI_4).sin_cos();
                [DVec3::new(r * c, r * s, 0.0), DVec3::new(r * c, r * s, top)]
            })
            .collect();
        let opts = FillOptions {
            supports: vec![Surface::Cylinder(crate::surface::Cylinder {
                frame,
                radius: r,
            })],
            support_points: vec![face],
            passing: None,
        };
        let s = fill_with(&boundary, &opts).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        let surf = &s.faces[0].surface;
        let Surface::Bspline(b) = surf else {
            panic!("a free-form fill");
        };
        let [[ua, ub], [va, vb]] = b.domain();
        let at = |su: f64, sv: f64| DVec2::new(ua + (ub - ua) * su, va + (vb - va) * sv);
        // The dome rises above the rim.
        let peak = (0..=20)
            .flat_map(|i| (0..=20).map(move |j| (i as f64 / 20.0, j as f64 / 20.0)))
            .map(|(x, y)| surf.eval(at(x, y)).z)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(peak > top + 0.2 * r, "the dome's top: {peak}");
        // Mid-sides: the fill leaves the rim upwards, in the cylinder's
        // tangent plane.
        for (su, sv, dir, sign) in [
            (0.5, 0.0, 1, 1.0),
            (0.5, 1.0, 1, -1.0),
            (0.0, 0.5, 0, 1.0),
            (1.0, 0.5, 0, -1.0),
        ] {
            let uv = at(su, sv);
            let p = surf.eval(uv);
            let across = (sign * b.d1(uv)[dir]).normalize();
            let radial = DVec3::new(p.x, p.y, 0.0).normalize();
            // Within a tenth of a degree (tangency is checked at half a degree).
            assert!(
                across.dot(radial).abs() < 0.1f64.to_radians(),
                "tangent at {p}: {across}"
            );
            assert!(across.z > 0.99, "upwards at {p}: {across}");
        }
        // No folds: every rim point is reached only on the rim.
        for e in &s.edges {
            for k in 0..=32 {
                let p = e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 32.0);
                let uv = surf.project(p);
                let x = ((uv.x - ua) / (ub - ua)).min((ub - uv.x) / (ub - ua));
                let y = ((uv.y - va) / (vb - va)).min((vb - uv.y) / (vb - va));
                assert!(x.min(y).abs() < 1e-6, "{p} found inside at {uv}");
            }
        }
        let area = crate::measure::face_properties(&s, 0).unwrap().area;
        assert!(area > PI * r * r * 1.2, "the dome's area: {area}");
        // Its rim as the exact circle a sewn neighbour leaves on it: the
        // same area (the corners, where the sides meet tangentially, are
        // degenerate; the circle's points must map onto the sides).
        let mut sewn = s.clone();
        for e in &mut sewn.edges {
            let ang = |p: DVec3| p.y.atan2(p.x);
            let (a, m) = (e.eval(e.t0), e.eval(0.5 * (e.t0 + e.t1)));
            let turn = (ang(m) - ang(a) + PI).rem_euclid(2.0 * PI) - PI;
            let sign = turn.signum();
            e.curve = Curve::Circle(crate::curve::Circle {
                center: DVec3::new(0.0, 0.0, top),
                x: DVec3::X,
                y: DVec3::Y * sign,
                radius: r,
            });
            e.t0 = sign * ang(a);
            e.t1 = e.t0 + FRAC_PI_2;
        }
        let again = crate::measure::face_properties(&sewn, 0).unwrap().area;
        assert!(
            (again - area).abs() <= 1e-6 * area,
            "sewn rim: {again}, own: {area}"
        );
    }

    #[test]
    fn a_fill_through_a_point_and_tangent_to_a_plane() {
        let boundary = square(0.0, 10.0);
        let opts = FillOptions {
            supports: Vec::new(),
            support_points: Vec::new(),
            passing: Some(DVec3::new(0.0, 0.0, 4.0)),
        };
        let s = fill_with(&boundary, &opts).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        assert!(s.faces[0].surface.distance(DVec3::new(0.0, 0.0, 4.0)) < 1e-6);
        // Tangent to the plane of the boundary as well: still through it.
        let opts = FillOptions {
            supports: vec![Surface::Plane(Plane {
                origin: DVec3::ZERO,
                x: DVec3::X,
                y: DVec3::Y,
            })],
            support_points: Vec::new(),
            passing: Some(DVec3::new(0.0, 0.0, 4.0)),
        };
        let s = fill_with(&boundary, &opts).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
    }
}
