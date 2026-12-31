// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dimensions, geometrical tolerances and datum features of a drawing view
//! (docs/design/drafting.md section 10).
//!
//! A dimension does not store 2D coordinates of what it measures. It stores
//! references to the view's projected edges: the model edge each comes
//! from (`hlr::ProjectedEdge::source`), the point of it that counts, and
//! the geometry it had when it was last found. When the view is projected
//! again, every reference is looked up in the new projection
//! ([`refresh`]), so the dimension follows the model (associativity). A
//! reference that is no longer there marks the dimension as lost, an
//! isolated dimension: it is drawn where it was last,
//! and the view's tree row says so.
//!
//! Everything is kept in the view plane (model millimetres) and drawn
//! through `drafting_symbols` with a style shrunk by the view's scale
//! ([`view_style`]), so the written values are model lengths while text and
//! arrows keep their paper size.

use crate::drafting_symbols::dimension::{self as dimsym, Dim, End, Orientation};
use crate::drafting_symbols::fold::Fold;
use crate::drafting_symbols::slope;
use crate::drafting_symbols::tolerance::{prefix_with_sign, DimText, Tolerance};
use crate::drafting_symbols::{ArrowKind, Style};
use crate::drawing::{CachedPrim, ItemId, View, ViewCache};
use crate::drawing_corner::side_of;
use crate::drawing_dim_gaps::{interrupted, DimGap, Ray};
use crate::drawing_dim_look::{DimLook, StoredFrame};
use glam::DVec2;
use kangal_base::unit_system::UnitSystem;
use kangal_kernel::draw2d::{Prim, Stroke};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::f64::consts::TAU;

mod apart;
mod dxf;
mod notes;
mod said;

pub use dxf::as_dxf;
pub use notes::{
    characteristic_index, datum_letters, frame_faults, material, parse_datums, parse_marks, Attach,
    FrameLine, GdtNote, NoteKind, CHARACTERISTICS, CHARACTERISTIC_KEYS,
};

/// How near (paper mm) a click must be to an edge to pick it.
pub const PICK_TOLERANCE: f64 = 1.5;
/// How far (paper mm) a dimension placed with OK sits from what it
/// measures.
pub const DEFAULT_OFFSET: f64 = 10.0;
/// The spacing (paper mm) of stacked dimension lines.
pub const STACK_SPACING: f64 = 7.0;

/// Where a dimension goes that nobody placed by hand, paper mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spacing {
    /// From what it measures to its line.
    pub offset: f64,
    /// From one line to the next.
    pub between: f64,
}

impl Default for Spacing {
    fn default() -> Self {
        Spacing {
            offset: DEFAULT_OFFSET,
            between: STACK_SPACING,
        }
    }
}

/// Which point of a referenced edge counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefPoint {
    Start,
    End,
    Mid,
    Center,
    /// The point of a circle or an arc farthest to the left of the view.
    Left,
    Right,
    Bottom,
    Top,
}

/// A reference to a projected edge of the view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GeomRef {
    /// The solid and the B-rep edge it is the projection of, or the face
    /// whose outline it is (`hlr::silhouette_of`).
    pub edge: [usize; 2],
    /// The point of it that counts; absent: the whole edge (a line's
    /// length, a circle's radius).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<RefPoint>,
    /// Its geometry when it was last found, in the view plane.
    pub last: CachedPrim,
    /// How many edges the view showed then: while there are as many, `edge`
    /// is still the number of the same one. Absent: not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub among: Option<usize>,
    /// A second line: what counts is the point where the two would meet
    /// (`drawing_corner`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crossing: Option<Box<GeomRef>>,
}

/// How many edges of the model `cache` shows.
pub fn edges_shown(cache: &ViewCache) -> usize {
    let all = cache.edges.iter().chain(&cache.threads);
    let shown: std::collections::BTreeSet<[usize; 2]> = all.filter_map(|e| e.source).collect();
    shown.len()
}

fn v2(p: [f64; 2]) -> DVec2 {
    DVec2::from_array(p)
}

fn same_shape(a: &CachedPrim, b: &CachedPrim) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// Is `a` the same geometry as `b`, within `tol`? A line matches in
/// either direction.
fn same_geometry(a: &CachedPrim, b: &CachedPrim, tol: f64) -> bool {
    let near = |p: [f64; 2], q: [f64; 2]| v2(p).distance(v2(q)) <= tol;
    match (a, b) {
        (CachedPrim::Line { a: a0, b: a1 }, CachedPrim::Line { a: b0, b: b1 }) => {
            (near(*a0, *b0) && near(*a1, *b1)) || (near(*a0, *b1) && near(*a1, *b0))
        }
        (
            CachedPrim::Circle {
                center: c0,
                radius: r0,
            },
            CachedPrim::Circle {
                center: c1,
                radius: r1,
            },
        )
        | (
            CachedPrim::Arc {
                center: c0,
                radius: r0,
                ..
            },
            CachedPrim::Arc {
                center: c1,
                radius: r1,
                ..
            },
        ) => near(*c0, *c1) && (r0 - r1).abs() <= tol,
        (CachedPrim::Polyline { points: p, .. }, CachedPrim::Polyline { points: q, .. }) => {
            p.len() == q.len() && p.iter().zip(q).all(|(a, b)| near(*a, *b))
        }
        _ => false,
    }
}

/// The pieces of one edge (split where it turns hidden, clipped by a
/// detail) joined again: a line from its first to its last point along
/// the direction of `like`, otherwise the longest piece.
fn join(pieces: &[&CachedPrim], like: &CachedPrim) -> Option<CachedPrim> {
    let first = *pieces.first()?;
    if let (CachedPrim::Line { .. }, CachedPrim::Line { a, b }) = (first, like) {
        let d = (v2(*b) - v2(*a)).try_normalize().unwrap_or(DVec2::X);
        let mut lo: Option<(f64, DVec2)> = None;
        let mut hi: Option<(f64, DVec2)> = None;
        for p in pieces {
            if let CachedPrim::Line { a, b } = p {
                for q in [v2(*a), v2(*b)] {
                    let t = q.dot(d);
                    if lo.is_none_or(|(l, _)| t < l) {
                        lo = Some((t, q));
                    }
                    if hi.is_none_or(|(h, _)| t > h) {
                        hi = Some((t, q));
                    }
                }
            }
        }
        return Some(CachedPrim::Line {
            a: lo?.1.to_array(),
            b: hi?.1.to_array(),
        });
    }
    pieces
        .iter()
        .max_by(|a, b| length(a).total_cmp(&length(b)))
        .map(|p| (*p).clone())
}

/// Where a stored piece lies: the middle of a line, a centre.
fn middle(p: &CachedPrim) -> DVec2 {
    match p {
        CachedPrim::Line { a, b } => (v2(*a) + v2(*b)) / 2.0,
        CachedPrim::Arc { center, .. } | CachedPrim::Circle { center, .. } => v2(*center),
        CachedPrim::Polyline { points, .. } => {
            points.get(points.len() / 2).map_or(DVec2::ZERO, |p| v2(*p))
        }
    }
}

/// Have two pieces of one shape the same direction or radius?
fn is_like(a: &CachedPrim, b: &CachedPrim) -> bool {
    let along = |a: &[f64; 2], b: &[f64; 2]| (v2(*b) - v2(*a)).normalize_or_zero();
    match (a, b) {
        (CachedPrim::Line { a: a0, b: a1 }, CachedPrim::Line { a: b0, b: b1 }) => {
            along(a0, a1).perp_dot(along(b0, b1)).abs() <= 1e-6
        }
        (CachedPrim::Circle { radius: r, .. }, CachedPrim::Circle { radius: s, .. })
        | (CachedPrim::Arc { radius: r, .. }, CachedPrim::Arc { radius: s, .. }) => {
            (r - s).abs() <= 1e-6 * (1.0 + s)
        }
        _ => true,
    }
}

/// The length of a stored piece (a circle's circumference).
fn length(p: &CachedPrim) -> f64 {
    match p {
        CachedPrim::Line { a, b } => v2(*a).distance(v2(*b)),
        CachedPrim::Arc {
            radius, start, end, ..
        } => radius * (end - start).rem_euclid(TAU),
        CachedPrim::Circle { radius, .. } => radius * TAU,
        CachedPrim::Polyline { points, .. } => {
            points.windows(2).map(|w| v2(w[0]).distance(v2(w[1]))).sum()
        }
    }
}

impl GeomRef {
    /// Looks the edge up in `cache` again; true when found. In turn: the
    /// same edge with the same geometry; any edge with the same geometry
    /// (the model's edges were numbered anew); the same edge, moved (the
    /// model changed), while the view shows as many edges as before, else
    /// the one edge like it nearby. The reference takes the edge and geometry
    /// found.
    pub fn resolve(&mut self, cache: &ViewCache) -> bool {
        let shown = edges_shown(cache);
        let found = self.find(cache, self.among.is_none_or(|n| n == shown));
        if found {
            self.among = Some(shown);
        }
        let other = self.crossing.as_mut().is_none_or(|o| o.resolve(cache));
        // Both edges are there and still meet.
        found && other && (self.crossing.is_none() || self.corner().is_some())
    }

    /// `numbered`: the number of an edge still says which it is.
    fn find(&mut self, cache: &ViewCache, numbered: bool) -> bool {
        let tol = 1e-6 * (1.0 + length(&self.last));
        let of = |edge: [usize; 2]| -> Vec<&CachedPrim> {
            cache
                .edges
                .iter()
                .chain(&cache.threads)
                .filter(|e| e.source == Some(edge) && same_shape(&e.prim, &self.last))
                .map(|e| &e.prim)
                .collect()
        };
        if let Some(g) = join(&of(self.edge), &self.last) {
            if same_geometry(&g, &self.last, tol) {
                self.last = g;
                return true;
            }
        }
        let renumbered = cache.edges.iter().chain(&cache.threads).find_map(|e| {
            let edge = e.source?;
            let g = join(&of(edge), &self.last)?;
            same_geometry(&g, &self.last, tol).then_some((edge, g))
        });
        if let Some((edge, g)) = renumbered {
            self.edge = edge;
            self.last = g;
            return true;
        }
        let same = join(&of(self.edge), &self.last).map(|g| (self.edge, g));
        let moved = match numbered {
            true => same,
            false => self.nearest_alike(cache, &of),
        };
        let Some((edge, g)) = moved else {
            return false;
        };
        self.edge = edge;
        self.last = g;
        true
    }

    /// The edge of its direction or radius that lies nearest to where it was,
    /// when the next one is at least twice as far away.
    fn nearest_alike<'a>(
        &self,
        cache: &ViewCache,
        of: &dyn Fn([usize; 2]) -> Vec<&'a CachedPrim>,
    ) -> Option<([usize; 2], CachedPrim)> {
        let all = cache.edges.iter().chain(&cache.threads);
        let edges: std::collections::BTreeSet<_> = all.filter_map(|e| e.source).collect();
        let was = middle(&self.last);
        let mut found: Vec<(f64, [usize; 2], CachedPrim)> = (edges.into_iter())
            .filter_map(|edge| Some((edge, join(&of(edge), &self.last)?)))
            .filter(|(_, g)| is_like(g, &self.last))
            .map(|(edge, g)| (middle(&g).distance(was), edge, g))
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let next = found.get(1).map_or(f64::INFINITY, |n| n.0);
        let (off, edge, g) = found.into_iter().next()?;
        (next >= 2.0 * off).then_some((edge, g))
    }

    /// The point it stands for: the chosen point, or a line's middle and a
    /// circle's centre.
    pub fn point(&self) -> DVec2 {
        let own = self.point.and_then(|w| side_of(&self.last, w));
        if let Some(p) = self.corner().or(own) {
            return p;
        }
        match (&self.last, self.point) {
            (CachedPrim::Line { a, .. }, Some(RefPoint::Start)) => v2(*a),
            (CachedPrim::Line { b, .. }, Some(RefPoint::End)) => v2(*b),
            (CachedPrim::Line { a, b }, _) => (v2(*a) + v2(*b)) / 2.0,
            (
                CachedPrim::Arc {
                    center,
                    radius,
                    start,
                    ..
                },
                Some(RefPoint::Start),
            ) => v2(*center) + DVec2::from_angle(*start) * *radius,
            (
                CachedPrim::Arc {
                    center,
                    radius,
                    end,
                    ..
                },
                Some(RefPoint::End),
            ) => v2(*center) + DVec2::from_angle(*end) * *radius,
            (CachedPrim::Arc { center, .. } | CachedPrim::Circle { center, .. }, _) => v2(*center),
            (CachedPrim::Polyline { points, .. }, Some(RefPoint::End)) => {
                points.last().map_or(DVec2::ZERO, |p| v2(*p))
            }
            (CachedPrim::Polyline { points, .. }, _) => {
                points.first().map_or(DVec2::ZERO, |p| v2(*p))
            }
        }
    }

    /// The whole line it refers to, when it is a whole line.
    pub fn line(&self) -> Option<(DVec2, DVec2)> {
        match (&self.last, self.point) {
            (CachedPrim::Line { a, b }, None) if self.crossing.is_none() => Some((v2(*a), v2(*b))),
            _ => None,
        }
    }

    /// The whole circle or arc it refers to: centre and radius.
    pub fn circle(&self) -> Option<(DVec2, f64)> {
        match (&self.last, self.point) {
            (
                CachedPrim::Circle { center, radius } | CachedPrim::Arc { center, radius, .. },
                None | Some(RefPoint::Center),
            ) => Some((v2(*center), *radius)),
            _ => None,
        }
    }
}

/// The distance from `q` to a stored piece, and the nearest point on it.
pub fn nearest(p: &CachedPrim, q: DVec2) -> (f64, DVec2) {
    let on_segment = |a: DVec2, b: DVec2| {
        let d = b - a;
        let t = if d.length_squared() > 0.0 {
            ((q - a).dot(d) / d.length_squared()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let f = a + d * t;
        (f.distance(q), f)
    };
    match p {
        CachedPrim::Line { a, b } => on_segment(v2(*a), v2(*b)),
        CachedPrim::Circle { center, radius } => {
            let c = v2(*center);
            let f = c + (q - c).try_normalize().unwrap_or(DVec2::X) * *radius;
            (f.distance(q), f)
        }
        CachedPrim::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let c = v2(*center);
            let t = (q - c).y.atan2((q - c).x);
            let sweep = (end - start).rem_euclid(TAU);
            if (t - start).rem_euclid(TAU) <= sweep {
                let f = c + DVec2::from_angle(t) * *radius;
                (f.distance(q), f)
            } else {
                let a = c + DVec2::from_angle(*start) * *radius;
                let b = c + DVec2::from_angle(*end) * *radius;
                if a.distance(q) <= b.distance(q) {
                    (a.distance(q), a)
                } else {
                    (b.distance(q), b)
                }
            }
        }
        CachedPrim::Polyline { points, closed } => {
            let mut best = (f64::INFINITY, q);
            let n = points.len();
            let segs = if *closed { n } else { n.saturating_sub(1) };
            for i in 0..segs {
                let r = on_segment(v2(points[i]), v2(points[(i + 1) % n]));
                if r.0 < best.0 {
                    best = r;
                }
            }
            best
        }
    }
}

/// The edge of view `v` under `q` (view plane), within `tol`: one that
/// comes from a model edge and is a line, circle or arc, the nearest.
/// Returns the reference to it (the whole edge) and its distance. What
/// dimensions measure.
pub fn pick_edge(v: &View, q: DVec2, tol: f64) -> Option<(GeomRef, f64)> {
    pick(v, q, tol, false)
}

/// As [`pick_edge`], and curves drawn as polylines too (a circle seen
/// edge-on, a spline): what an annotation points at needs only a point
/// of its edge.
pub fn pick_any_edge(v: &View, q: DVec2, tol: f64) -> Option<(GeomRef, f64)> {
    pick(v, q, tol, true)
}

fn pick(v: &View, q: DVec2, tol: f64, polylines: bool) -> Option<(GeomRef, f64)> {
    let mut best: Option<(&crate::drawing::CachedEdge, f64)> = None;
    for e in &v.cache.edges {
        if e.pen == crate::view_rules::EdgePen::Off {
            continue;
        }
        if e.source.is_none() || (!polylines && matches!(e.prim, CachedPrim::Polyline { .. })) {
            continue;
        }
        let (dist, on) = nearest(&e.prim, q);
        if dist <= tol && v.shows(on, tol) && best.is_none_or(|(_, d)| dist < d) {
            best = Some((e, dist));
        }
    }
    best.and_then(|(e, dist)| Some((reference_to(v, e)?, dist)))
}

/// The vertex of view `v` nearest `q` (view plane) within `tol`: an end
/// of a line or an arc, or the centre of a circle or an arc, of an edge
/// that comes from a model edge. Returns the reference to that point and
/// its distance.
pub fn pick_vertex(v: &View, q: DVec2, tol: f64) -> Option<(GeomRef, f64)> {
    let mut best: Option<(GeomRef, f64)> = None;
    for e in &v.cache.edges {
        let points: &[RefPoint] = match e.prim {
            CachedPrim::Line { .. } => &[RefPoint::Start, RefPoint::End],
            CachedPrim::Arc { .. } => &[RefPoint::Start, RefPoint::End, RefPoint::Center],
            CachedPrim::Circle { .. } => &[RefPoint::Center],
            CachedPrim::Polyline { .. } => &[],
        };
        if points.is_empty() || e.source.is_none() {
            continue;
        }
        let Some(whole) = reference_to(v, e) else {
            continue;
        };
        for k in points {
            let mut r = whole.clone();
            r.point = Some(*k);
            let d = r.point().distance(q);
            if d <= tol && v.shows(r.point(), tol) && best.as_ref().is_none_or(|b| d < b.1) {
                best = Some((r, d));
            }
        }
    }
    best
}

/// The reference to edge `e` of view `v` (one with a model edge): the
/// whole edge, its pieces joined.
pub fn reference_to(v: &View, e: &crate::drawing::CachedEdge) -> Option<GeomRef> {
    let edge = e.source?;
    let pieces: Vec<&CachedPrim> = v
        .cache
        .edges
        .iter()
        .chain(&v.cache.threads)
        .filter(|o| o.source == Some(edge) && same_shape(&o.prim, &e.prim))
        .map(|o| &o.prim)
        .collect();
    let last = join(&pieces, &e.prim).unwrap_or_else(|| e.prim.clone());
    Some(GeomRef {
        edge,
        point: None,
        last,
        among: Some(edges_shown(&v.cache)),
        crossing: None,
    })
}

/// The style of a view at `scale`: sizes divided by the scale, so that
/// what is drawn in the view plane has its paper size once placed.
pub fn view_style(scale: f64) -> Style {
    Style::default().shrunk(1.0 / scale.max(1e-9))
}

// ---- Dimensions ------------------------------------------------------------------------

/// The direction a linear dimension measures in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DimOrientation {
    /// Chosen by where the dimension line is put: above or below
    /// horizontal, beside vertical, otherwise along the points.
    #[default]
    Auto,
    Horizontal,
    Vertical,
    Aligned,
}

impl DimOrientation {
    pub const ALL: [DimOrientation; 4] = [
        DimOrientation::Auto,
        DimOrientation::Horizontal,
        DimOrientation::Vertical,
        DimOrientation::Aligned,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "drw_dim_auto",
        "drw_dim_horizontal",
        "drw_dim_vertical",
        "drw_dim_aligned",
    ];

    fn is_auto(&self) -> bool {
        *self == DimOrientation::Auto
    }

    /// The measuring direction for points `p1`, `p2` with the line through
    /// `at`.
    fn resolve(self, p1: DVec2, p2: DVec2, at: DVec2) -> Orientation {
        match self {
            DimOrientation::Horizontal => Orientation::Horizontal,
            DimOrientation::Vertical => Orientation::Vertical,
            DimOrientation::Aligned => Orientation::Aligned,
            DimOrientation::Auto => {
                let (lo, hi) = (p1.min(p2), p1.max(p2));
                let within_x = at.x >= lo.x && at.x <= hi.x;
                let within_y = at.y >= lo.y && at.y <= hi.y;
                let d = p2 - p1;
                let tiny = 1e-9 * (1.0 + d.length());
                if d.y.abs() <= tiny || (within_x && !within_y) {
                    Orientation::Horizontal
                } else if d.x.abs() <= tiny || (within_y && !within_x) {
                    Orientation::Vertical
                } else {
                    Orientation::Aligned
                }
            }
        }
    }
}

/// What a dimension measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DimKind {
    /// A length or distance: one line, or two references.
    Linear {
        #[serde(default, skip_serializing_if = "DimOrientation::is_auto")]
        orientation: DimOrientation,
    },
    /// The angle between two lines.
    Angle,
    /// The radius of a circle or arc.
    Radius,
    /// The diameter of a circle or arc.
    Diameter,
    /// A chamfer edge, against a reference line (absent: the view's x).
    Chamfer,
    /// How much a line rises against a reference line (absent: the view's
    /// x).
    Slope,
    /// The taper of the cone whose two outlines it refers to.
    Taper,
    /// The length of an arc, a circle or another curve along it.
    Curve,
    /// Each pair of neighbouring points, on one line.
    Chained {
        #[serde(default, skip_serializing_if = "DimOrientation::is_auto")]
        orientation: DimOrientation,
    },
    /// Every point from the first, on one line with running values.
    Cumulated {
        #[serde(default, skip_serializing_if = "DimOrientation::is_auto")]
        orientation: DimOrientation,
    },
    /// Every point from the first, each on its own line.
    Stacked {
        #[serde(default, skip_serializing_if = "DimOrientation::is_auto")]
        orientation: DimOrientation,
    },
}

/// The tolerance written with a dimension (`drafting_symbols::Tolerance`).
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub enum StoredTolerance {
    #[default]
    None,
    /// "±0.1".
    Symmetric(f64),
    /// Upper and lower deviations.
    Deviations { upper: f64, lower: f64 },
    /// The two limits, written in place of the value.
    Limits { upper: f64, lower: f64 },
    /// An ISO 286 class or fit ("H7", "H7/g6"); `values` writes the
    /// deviations of the first class after it.
    Class {
        class: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        values: bool,
    },
}

impl StoredTolerance {
    pub const KEYS: &'static [&'static str] = &[
        "drw_tol_none",
        "drw_tol_symmetric",
        "drw_tol_deviations",
        "drw_tol_limits",
        "drw_tol_class",
    ];

    pub fn index(&self) -> usize {
        match self {
            StoredTolerance::None => 0,
            StoredTolerance::Symmetric(_) => 1,
            StoredTolerance::Deviations { .. } => 2,
            StoredTolerance::Limits { .. } => 3,
            StoredTolerance::Class { .. } => 4,
        }
    }

    fn is_none(&self) -> bool {
        *self == StoredTolerance::None
    }

    fn tolerance(&self) -> Tolerance {
        match self {
            StoredTolerance::None => Tolerance::None,
            StoredTolerance::Symmetric(t) => Tolerance::Symmetric(*t),
            StoredTolerance::Deviations { upper, lower } => Tolerance::Deviations {
                upper: *upper,
                lower: *lower,
            },
            StoredTolerance::Limits { upper, lower } => Tolerance::Limits {
                upper: *upper,
                lower: *lower,
            },
            StoredTolerance::Class { class, values } => Tolerance::Class {
                class: class.clone(),
                values: *values,
            },
        }
    }
}

/// How the ends of a dimension line are marked (`ArrowKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredArrow {
    #[default]
    Open,
    Filled,
    Closed,
    Oblique,
    Dot,
    None,
}

impl StoredArrow {
    pub const ALL: [StoredArrow; 6] = [
        StoredArrow::Open,
        StoredArrow::Filled,
        StoredArrow::Closed,
        StoredArrow::Oblique,
        StoredArrow::Dot,
        StoredArrow::None,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "drw_arrow_open",
        "drw_arrow_filled",
        "drw_arrow_closed",
        "drw_arrow_oblique",
        "drw_arrow_dot",
        "drw_arrow_none",
    ];

    fn is_open(&self) -> bool {
        *self == StoredArrow::Open
    }

    pub(crate) fn kind(self) -> ArrowKind {
        match self {
            StoredArrow::Open => ArrowKind::Open,
            StoredArrow::Filled => ArrowKind::Filled,
            StoredArrow::Closed => ArrowKind::Closed,
            StoredArrow::Oblique => ArrowKind::Oblique,
            StoredArrow::Dot => ArrowKind::Dot,
            StoredArrow::None => ArrowKind::None,
        }
    }
}

/// A dimension of a view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dimension {
    pub id: ItemId,
    pub kind: DimKind,
    /// What it measures, in order.
    pub refs: Vec<GeomRef>,
    /// A point the dimension line (or a radius's text) passes through,
    /// view plane.
    pub at: [f64; 2],
    /// Written before the value ("Ø", "R", "2x").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prefix: String,
    /// Written in place of the measured value (a fake dimension).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Written after the value.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub suffix: String,
    /// Written under the dimension line.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub below: String,
    #[serde(default, skip_serializing_if = "StoredTolerance::is_none")]
    pub tolerance: StoredTolerance,
    #[serde(default, skip_serializing_if = "StoredArrow::is_open")]
    pub arrow: StoredArrow,
    /// Decimals, second unit, frame, arrow side.
    #[serde(default, skip_serializing_if = "DimLook::is_default")]
    pub look: DimLook,
    /// A reference was not found when the view was last projected: drawn
    /// where it last was (an isolated dimension).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
    /// The text moved along its dimension line from where it would go,
    /// view-plane mm (the text dragged along the line).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_shift: Option<f64>,
    /// The 3D dimension it was generated from (Generate Dimensions):
    /// `Sketch.1\Length.3`, `Pad.1\FirstLimit`. A second run does not generate
    /// it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated: Option<String>,
    /// The stretches of its extension lines that are not drawn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<DimGap>,
    /// Written over the value, as `below` is under the line.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub above: String,
    /// How many rounds like its own the view shows, as last counted: written
    /// before the value (`4x`). Absent: not counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    /// What it said before the model changed, until somebody confirms the new
    /// value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
}

/// What a dimension measures, worked out from its references (view plane).
enum Measure {
    Linear(DVec2, DVec2, Orientation),
    Angle(DVec2, DVec2, DVec2),
    Radius(DVec2, f64),
    Diameter(DVec2, f64),
    Chamfer(DVec2, DVec2, DVec2),
    Slope([DVec2; 2], DVec2),
    Taper([DVec2; 2], [DVec2; 2]),
    /// Centre, radius, start and sweep.
    Arc(DVec2, f64, [f64; 2]),
    /// The length of a curve and the point of it pointed at.
    Curve(f64, DVec2),
    Chain(Vec<DVec2>, Orientation),
}

fn foot(p: DVec2, a: DVec2, b: DVec2) -> DVec2 {
    let d = (b - a).try_normalize().unwrap_or(DVec2::X);
    a + d * (p - a).dot(d)
}

fn cross(a: DVec2, b: DVec2) -> f64 {
    a.x * b.y - a.y * b.x
}

/// Do the lines `l1` and `l2` run parallel?
pub fn parallel(l1: (DVec2, DVec2), l2: (DVec2, DVec2)) -> bool {
    let d1 = (l1.1 - l1.0).normalize_or_zero();
    let d2 = (l2.1 - l2.0).normalize_or_zero();
    cross(d1, d2).abs() < 1e-6
}

fn normal(l: (DVec2, DVec2)) -> DVec2 {
    let d = (l.1 - l.0).normalize_or_zero();
    DVec2::new(-d.y, d.x)
}

/// How far the middle of `l` moves on the paper of a broken view.
fn moved(l: &[DVec2; 2], fold: &Fold) -> DVec2 {
    let mid = l[0].midpoint(l[1]);
    fold.to_paper(mid) - mid
}

/// The end of line `l` farther from `p`.
fn far_end(l: (DVec2, DVec2), p: DVec2) -> DVec2 {
    if l.0.distance(p) >= l.1.distance(p) {
        l.0
    } else {
        l.1
    }
}

impl Dimension {
    /// A plain dimension: no text added, no tolerance, open arrows.
    pub fn new(id: ItemId, kind: DimKind, refs: Vec<GeomRef>, at: DVec2) -> Dimension {
        Dimension {
            id,
            kind,
            refs,
            at: at.to_array(),
            prefix: String::new(),
            value: None,
            suffix: String::new(),
            below: String::new(),
            tolerance: StoredTolerance::None,
            arrow: StoredArrow::Open,
            look: DimLook::default(),
            lost: false,
            text_shift: None,
            generated: None,
            gaps: Vec::new(),
            above: String::new(),
            count: None,
            was: None,
        }
    }

    pub fn at(&self) -> DVec2 {
        v2(self.at)
    }

    /// Dragged by `step` (view plane): a length's line moves across what
    /// it measures and its text slides along the line; any other
    /// dimension moves whole.
    pub fn drag(&mut self, step: DVec2) {
        if let (DimKind::Linear { .. }, Some((p1, p2, d))) = (self.kind, self.linear_frame()) {
            let along = step.dot(d);
            self.at = (self.at() + step - d * along).to_array();
            // The text's shift runs from the first extension line to the
            // second.
            let sign = if (p2 - p1).dot(d) >= 0.0 { 1.0 } else { -1.0 };
            let shift = self.text_shift.unwrap_or(0.0) + along * sign;
            self.text_shift = (shift.abs() > 1e-12).then_some(shift);
            return;
        }
        self.at = (self.at() + step).to_array();
    }

    fn measure(&self) -> Option<Measure> {
        let at = self.at();
        let r = &self.refs;
        Some(match self.kind {
            DimKind::Linear { orientation } => match r.as_slice() {
                [one] => {
                    let (a, b) = one.line()?;
                    Measure::Linear(a, b, orientation.resolve(a, b, at))
                }
                [r1, r2] => match (r1.line(), r2.line()) {
                    (Some(l1), Some(l2)) if parallel(l1, l2) => {
                        let p1 = (l1.0 + l1.1) / 2.0;
                        let p2 = foot(p1, l2.0, l2.1);
                        Measure::Linear(p1, p2, Orientation::Along(normal(l1)))
                    }
                    (Some(l), None) | (None, Some(l)) => {
                        let p = if r1.line().is_some() {
                            r2.point()
                        } else {
                            r1.point()
                        };
                        Measure::Linear(foot(p, l.0, l.1), p, Orientation::Along(normal(l)))
                    }
                    _ => {
                        let (p1, p2) = (r1.point(), r2.point());
                        Measure::Linear(p1, p2, orientation.resolve(p1, p2, at))
                    }
                },
                _ => return None,
            },
            DimKind::Angle => {
                let (l1, l2) = (r.first()?.line()?, r.get(1)?.line()?);
                if parallel(l1, l2) {
                    return None;
                }
                let (d1, d2) = (l1.1 - l1.0, l2.1 - l2.0);
                let t = cross(l2.0 - l1.0, d2) / cross(d1, d2);
                let vertex = l1.0 + d1 * t;
                Measure::Angle(vertex, far_end(l1, vertex), far_end(l2, vertex))
            }
            DimKind::Radius => {
                let (c, radius) = r.first()?.circle()?;
                Measure::Radius(c, radius)
            }
            DimKind::Diameter => {
                let (c, radius) = r.first()?.circle()?;
                Measure::Diameter(c, radius)
            }
            DimKind::Chamfer => {
                let (a, b) = r.first()?.line()?;
                Measure::Chamfer(a, b, self.reference())
            }
            DimKind::Slope => {
                let (a, b) = r.first()?.line()?;
                Measure::Slope([a, b], self.reference())
            }
            DimKind::Taper => {
                let (l1, l2) = (r.first()?.line()?, r.get(1)?.line()?);
                Measure::Taper(l1.into(), l2.into())
            }
            DimKind::Curve => {
                let curve = &r.first()?.last;
                match curve {
                    CachedPrim::Arc {
                        center,
                        radius,
                        start,
                        end,
                    } => {
                        let sweep = (end - start).rem_euclid(TAU);
                        Measure::Arc(v2(*center), *radius, [*start, sweep])
                    }
                    c => Measure::Curve(length(c), nearest(c, at).1),
                }
            }
            DimKind::Chained { orientation }
            | DimKind::Cumulated { orientation }
            | DimKind::Stacked { orientation } => {
                let points: Vec<DVec2> = r.iter().map(GeomRef::point).collect();
                if points.len() < 2 {
                    return None;
                }
                let o = orientation.resolve(points[0], points[points.len() - 1], at);
                Measure::Chain(points, o)
            }
        })
    }

    /// The direction a chamfer or a slope is measured against.
    fn reference(&self) -> DVec2 {
        match self.refs.get(1).and_then(GeomRef::line) {
            Some((p, q)) => q - p,
            None => DVec2::X,
        }
    }

    fn dim(&self) -> Dim {
        Dim {
            text: DimText {
                prefix: self.counted_prefix(),
                value: self.value.clone(),
                suffix: self.suffix.clone(),
                below: self.below.clone(),
                above: self.above.clone(),
                tolerance: self.tolerance.tolerance(),
                look: self.look.value(),
            },
            arrow: self.arrow.kind(),
            placement: self.look.placement(),
            text_shift: self.text_shift,
            fold: Fold::default(),
            half: self.look.half.then_some(End::First),
            slant: self.look.slant.map(f64::to_radians),
            hidden: self.look.no_extension,
            beside: self.look.beside,
            radius: self.look.radius.form(),
        }
    }

    /// Its strokes in the view plane, drawn with `style` (`view_style`).
    pub fn plane_strokes(&self, style: &Style) -> Vec<Stroke> {
        self.strokes_on(&Fold::default(), &|_| true, style)
    }

    /// Its strokes on the paper of a view shortened by `fold` that shows the
    /// points `shown` says: a length to a point not shown is drawn half.
    pub fn strokes_on(
        &self,
        fold: &Fold,
        shown: &dyn Fn(DVec2) -> bool,
        style: &Style,
    ) -> Vec<Stroke> {
        let mut whole = self.whole_strokes(fold, shown, style);
        if fold.is_flat() {
            whole.extend(self.refs.iter().flat_map(|r| r.corner_lines(style)));
        }
        interrupted(whole, &self.extension_rays(fold), &self.gaps)
    }

    /// The extension lines of a length or a row of lengths, one for each
    /// point measured, on the paper of a view shortened by `fold`.
    pub fn extension_rays(&self, fold: &Fold) -> Vec<Ray> {
        let (points, o) = match self.measure() {
            Some(Measure::Linear(a, b, o)) => (vec![a, b], o),
            Some(Measure::Chain(points, o)) => (points, o),
            _ => return Vec::new(),
        };
        let points: Vec<DVec2> = points.into_iter().map(|p| fold.beside(p)).collect();
        let at = fold.beside(self.at());
        let d = o.direction(points[0], points[points.len() - 1]);
        let n = d.perp();
        let slant = self.look.slant.map(f64::to_radians);
        let ray = |from: DVec2| Ray {
            from,
            dir: (slant.and_then(|_| (dimsym::foot(from, at, d, slant) - from).try_normalize()))
                .unwrap_or(n * (at - from).dot(n).signum()),
        };
        points.into_iter().map(ray).collect()
    }

    fn whole_strokes(
        &self,
        fold: &Fold,
        shown: &dyn Fn(DVec2) -> bool,
        style: &Style,
    ) -> Vec<Stroke> {
        let Some(m) = self.measure() else {
            return Vec::new();
        };
        let at = fold.beside(self.at());
        let paper = |p: DVec2| fold.to_paper(p);
        let mut dim = self.dim();
        dim.fold = fold.clone();
        if let (StoredArrow::Open, Some(arrow)) = (self.arrow, style.arrow) {
            dim.arrow = arrow;
        }
        match &m {
            Measure::Linear(p1, p2, _) => match (shown(*p1), shown(*p2)) {
                (true, false) => dim.half = Some(End::First),
                (false, true) => dim.half = Some(End::Second),
                _ => {}
            },
            Measure::Diameter(c, r) => {
                let d = (self.at() - *c).normalize_or(DVec2::X) * *r;
                match (shown(*c + d), shown(*c - d)) {
                    (true, false) => dim.half = Some(End::First),
                    (false, true) => dim.half = Some(End::Second),
                    _ => {}
                }
            }
            _ => {}
        }
        match m {
            Measure::Linear(p1, p2, o) => dimsym::linear(p1, p2, at, o, &dim, style),
            Measure::Angle(v, p1, p2) => {
                // Moved as one, so that the angle stays what it is.
                let by = paper(p1) - p1;
                dimsym::angular(v + by, p1 + by, p2 + by, at, &dim, style)
            }
            Measure::Radius(c, r) => dimsym::radius(paper(c), r, at, &dim, style),
            Measure::Diameter(c, r) => dimsym::diameter(paper(c), r, at, &dim, style),
            Measure::Chamfer(a, b, reference) => {
                let (a, b) = (paper(a), paper(a) + b - a);
                dimsym::chamfer(a, b, reference, at, self.look.chamfer.form(), &dim, style)
            }
            Measure::Slope(l, reference) => {
                let by = moved(&l, fold);
                let form = self.look.slope.form();
                slope::slope(l.map(|p| p + by), reference, at, form, &dim, style)
            }
            Measure::Taper(l1, l2) => {
                let by = moved(&l1, fold);
                let (l1, l2) = (l1.map(|p| p + by), l2.map(|p| p + by));
                slope::taper(l1, l2, at, self.look.slope.form(), &dim, style)
            }
            Measure::Arc(c, r, turn) => slope::arc_length(paper(c), r, turn, at, &dim, style),
            Measure::Curve(long, on) => slope::curve_length(long, paper(on), at, &dim, style),
            Measure::Chain(points, o) => match self.kind {
                DimKind::Chained { .. } => dimsym::chained(&points, at, o, &dim, style),
                DimKind::Cumulated { .. } => {
                    dimsym::cumulated(points[0], &points[1..], at, o, &dim, style)
                }
                _ => dimsym::stacked(
                    points[0],
                    &points[1..],
                    at,
                    match self.look.spacing {
                        Some(typed) => typed * style.paper,
                        None => STACK_SPACING * style.text_height / Style::default().text_height,
                    },
                    o,
                    &dim,
                    style,
                ),
            },
        }
    }

    /// The unit direction of the dimension line of a length or a row of
    /// lengths, and a point it is measured from.
    pub fn line_direction(&self) -> Option<(DVec2, DVec2)> {
        let (first, last, o) = match self.measure()? {
            Measure::Linear(a, b, o) => (a, b, o),
            Measure::Chain(points, o) => (*points.first()?, *points.last()?, o),
            _ => return None,
        };
        Some((o.direction(first, last).try_normalize()?, first))
    }

    /// The point a tolerance frame or datum attached to it points at: the
    /// middle of a linear dimension's line, else its `at`, on the paper of a
    /// view shortened by `fold`.
    pub fn anchor(&self, fold: &Fold) -> DVec2 {
        let at = self.at();
        match self.measure() {
            Some(Measure::Linear(p1, p2, o)) => {
                let d = o.direction(p1, p2);
                let n = DVec2::new(-d.y, d.x);
                let (p1, p2, at) = (fold.beside(p1), fold.beside(p2), fold.beside(at));
                let e1 = p1 + n * (at - p1).dot(n);
                let e2 = p2 + n * (at - p2).dot(n);
                (e1 + e2) / 2.0
            }
            _ => fold.beside(at),
        }
    }

    /// The value it measures, unrounded: a length or a radius in view-plane
    /// mm (model mm), an angle in degrees; `None` when its references do
    /// not make a measure.
    pub fn measured(&self) -> Option<f64> {
        Some(match self.measure()? {
            Measure::Linear(p1, p2, o) => (p2 - p1).dot(o.direction(p1, p2)).abs(),
            Measure::Angle(v, p1, p2) => {
                let (_, sweep, _, _) = dimsym::angular_sector(v, p1, p2, self.at());
                sweep.to_degrees()
            }
            Measure::Radius(_, r) => r,
            Measure::Diameter(_, r) => 2.0 * r,
            Measure::Chamfer(a, b, r) => dimsym::chamfer_values(a, b, r).0,
            Measure::Slope([a, b], r) => slope::slope_of(a, b, r).0,
            Measure::Taper(l1, l2) => slope::taper_of(l1, l2).0,
            Measure::Arc(_, r, [_, sweep]) => r * sweep,
            Measure::Curve(long, _) => long,
            Measure::Chain(..) => return None,
        })
    }

    /// A linear dimension's measured points and the unit direction it
    /// measures in (view plane): what its line runs along.
    pub fn linear_frame(&self) -> Option<(DVec2, DVec2, DVec2)> {
        match self.measure()? {
            Measure::Linear(p1, p2, o) => Some((p1, p2, o.direction(p1, p2))),
            Measure::Chain(points, o) => {
                let (a, b) = (points[0], points[points.len() - 1]);
                Some((a, b, o.direction(a, b)))
            }
            _ => None,
        }
    }

    /// What it says, for its name: "25", "Ø10", "R5", "30°", "6x Ø11".
    pub fn label(&self) -> String {
        self.label_in(None)
    }

    /// The same in a drawing that keeps `units`.
    pub fn label_in(&self, units: Option<UnitSystem>) -> String {
        self.label_with(Style::default().written_in(units))
    }

    /// The same written with `style` ([`View::words`]).
    pub fn label_with(&self, mut style: Style) -> String {
        let step = |usual: f64| match self.look.decimals {
            Some(d) => 10f64.powi(-i32::from(d.min(8))),
            None => usual,
        };
        style.precision = step(style.precision);
        let ratio = step(style.angle_precision);
        let length = |v: f64| style.length(v);
        // An angle, a ratio.
        let value = |v: f64| crate::drafting_symbols::format_number(v, ratio, style.decimal);
        let text = self.value.clone().unwrap_or_else(|| match self.measure() {
            Some(Measure::Linear(p1, p2, o)) => length((p2 - p1).dot(o.direction(p1, p2)).abs()),
            Some(Measure::Angle(v, p1, p2)) => {
                let (_, sweep, _, _) = dimsym::angular_sector(v, p1, p2, self.at());
                format!("{}°", value(sweep.to_degrees()))
            }
            Some(Measure::Radius(_, r)) => length(r),
            Some(Measure::Diameter(_, r)) => length(2.0 * r),
            Some(Measure::Chamfer(a, b, r)) => {
                let (along, _, angle) = dimsym::chamfer_values(a, b, r);
                format!("{} x {}°", length(along), value(angle))
            }
            Some(Measure::Slope([a, b], r)) => {
                format!("Slope {}", value(slope::slope_of(a, b, r).0))
            }
            Some(Measure::Taper(l1, l2)) => format!("Taper {}", value(slope::taper_of(l1, l2).0)),
            Some(Measure::Arc(_, r, [_, sweep])) => format!("Arc {}", length(r * sweep)),
            Some(Measure::Curve(long, _)) => format!("Curve {}", length(long)),
            Some(Measure::Chain(points, _)) => format!("{} points", points.len()),
            None => String::new(),
        });
        // The sign of its kind, as it is drawn.
        let prefix = match (&self.value, &self.kind) {
            (None, DimKind::Radius) => prefix_with_sign(&self.counted_prefix(), "R"),
            (None, DimKind::Diameter) => prefix_with_sign(&self.counted_prefix(), "Ø"),
            _ => self.counted_prefix(),
        };
        format!("{prefix}{text}{}", self.suffix)
    }

    /// Where it goes when OK places it: off what it measures by
    /// the offset of `spacing`.
    pub fn default_at(kind: DimKind, refs: &[GeomRef], scale: f64, spacing: &Spacing) -> DVec2 {
        let off = spacing.offset / scale.max(1e-9);
        if let (DimKind::Radius | DimKind::Diameter, Some((c, r))) =
            (kind, refs.first().and_then(GeomRef::circle))
        {
            return c + DVec2::new(1.0, 1.0).normalize() * (r + off);
        }
        // The length of an arc outside it, over its middle.
        if let (DimKind::Curve, Some(curve)) = (kind, refs.first()) {
            let out = match curve.last {
                CachedPrim::Arc { start, end, .. } => {
                    DVec2::from_angle(start + (end - start).rem_euclid(TAU) / 2.0)
                }
                _ => DVec2::new(1.0, 1.0).normalize(),
            };
            return match curve.circle() {
                Some((c, r)) => c + out * (r + off),
                None => curve.point() + out * off,
            };
        }
        let points: Vec<DVec2> = refs
            .iter()
            .flat_map(|r| match r.line() {
                Some((a, b)) => vec![a, b],
                None => vec![r.point()],
            })
            .collect();
        let n = points.len().max(1) as f64;
        let mid = points.iter().sum::<DVec2>() / n;
        let (lo, hi) = points
            .iter()
            .fold((mid, mid), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let span = hi - lo;
        // Points one above the other: beside them, so that an automatic
        // orientation measures them vertically (above them it would read
        // as a horizontal distance of 0).
        if span.x <= 1e-9 * (1.0 + span.length()) && span.y > 0.0 {
            return DVec2::new(hi.x + off, mid.y);
        }
        DVec2::new(mid.x, hi.y + off)
    }
}

// ---- The view's annotations --------------------------------------------------------------

/// Looks every reference of view `v`'s dimensions and notes up in its
/// cache again (after a projection) and marks what was not found.
pub fn refresh(v: &mut View) {
    let words = v.words();
    let cache = &v.cache;
    for d in &mut v.dimensions {
        let before = d.label_with(words);
        let mut lost = false;
        for r in &mut d.refs {
            lost |= !r.resolve(cache);
        }
        d.lost = lost;
        d.recount(cache);
        d.note_change(before, words);
    }
    let dims: Vec<(ItemId, bool)> = v.dimensions.iter().map(|d| (d.id, d.lost)).collect();
    for n in &mut v.gdt {
        n.lost = match &mut n.attach {
            Attach::Edge { edge, near } => {
                let found = edge.resolve(cache);
                if found {
                    *near = nearest(&edge.last, v2(*near)).1.to_array();
                }
                !found
            }
            Attach::Dimension(id) => dims.iter().find(|(d, _)| d == id).is_none_or(|(_, l)| *l),
            // `drawing_part_notes::refresh` takes it from the part.
            Attach::Part { .. } => n.lost,
        };
    }
}

/// How many of view `v`'s dimensions, notes and annotations are lost.
pub fn lost_count(v: &View) -> usize {
    v.dimensions.iter().filter(|d| d.lost).count()
        + v.gdt.iter().filter(|n| n.lost).count()
        + crate::drawing_annot::lost_count(v)
}

/// How many dimensions of `v` measure between parts it shows moved apart.
pub fn apart_count(v: &View) -> usize {
    let all = v.dimensions.iter();
    all.filter(|d| d.is_apart(&v.cache)).count()
}

fn placed(strokes: Vec<Stroke>, v: &View) -> Vec<Stroke> {
    let (s, t) = (v.scale, v.position());
    strokes
        .into_iter()
        .map(|st| Stroke {
            prim: st.prim.placed(s, t),
            pen: st.pen,
        })
        .collect()
}

/// The sheet strokes of dimension `d` of view `v`.
pub fn dimension_strokes(v: &View, d: &Dimension) -> Vec<Stroke> {
    let near = PICK_TOLERANCE / v.scale.max(1e-9);
    let shown = |p: DVec2| v.shows(p, near);
    let mut d = Cow::Borrowed(d);
    if d.is_apart(&v.cache) && d.look.frame == StoredFrame::None {
        // In brackets: to be read, not to be made by.
        d.to_mut().look.frame = StoredFrame::Reference;
    }
    placed(d.strokes_on(&v.fold(), &shown, &v.style()), v)
}

/// The sheet strokes of note `n` of view `v`.
pub fn note_strokes(v: &View, n: &GdtNote) -> Vec<Stroke> {
    placed(n.plane_strokes(v, &v.style()), v)
}

/// The box (sheet mm) of `strokes`, text counted by its width.
pub fn bounds(strokes: &[Stroke]) -> Option<(DVec2, DVec2)> {
    let mut lo = DVec2::splat(f64::INFINITY);
    let mut hi = DVec2::splat(f64::NEG_INFINITY);
    let mut add = |p: DVec2| {
        lo = lo.min(p);
        hi = hi.max(p);
    };
    for s in strokes {
        match &s.prim {
            Prim::Line { a, b } => {
                add(*a);
                add(*b);
            }
            Prim::Arc { .. } | Prim::Circle { .. } => {
                if let Some((a, b)) = crate::drawing_dim_box::stroke_box(&s.prim) {
                    add(a);
                    add(b);
                }
            }
            Prim::Polyline { points, .. } => points.iter().for_each(|p| add(*p)),
            Prim::Area { loops, .. } => loops.iter().flatten().for_each(|p| add(*p)),
            Prim::Text {
                at, height, text, ..
            } => {
                let w = kangal_exchange::export::sheet2d::text_width(text, *height);
                let r = w.max(*height);
                add(*at - DVec2::splat(r));
                add(*at + DVec2::splat(r));
            }
        }
    }
    (lo.x <= hi.x).then_some((lo, hi))
}
