// SPDX-License-Identifier: AGPL-3.0-or-later
//! What part of its model a view puts on the sheet (docs/design/
//! drawing-views.md): stretches of a long part broken out of it, the half or
//! the region it is limited to, and the outlines inside which the material in
//! front is taken away. The breaks and the limit only change how the view is
//! drawn: its cache keeps the whole projection, so a dimension across a
//! break, or to a side not shown, still measures the model.

use crate::drafting_symbols::fold::Fold;
use crate::drawing::{CachedPrim, View};
use glam::DVec2;
use kangal_kernel::draw2d::{ClipRegion, Prim};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

fn is_default<T: Default + PartialEq>(t: &T) -> bool {
    *t == T::default()
}

/// Paper mm left between the two sides of a break when nothing else is said.
pub const BREAK_GAP: f64 = 4.0;

/// The axis of the view a stretch is taken out along.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BreakAxis {
    /// The view gets narrower; the break lines run up and down.
    #[default]
    X,
    /// The view gets lower; the break lines run across.
    Y,
}

impl BreakAxis {
    pub const KEYS: &'static [&'static str] = &["drw_break_across", "drw_break_down"];
}

/// A stretch taken out of a view, model mm along the axis of its plane.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewBreak {
    #[serde(default, skip_serializing_if = "is_default")]
    pub axis: BreakAxis,
    pub from: f64,
    pub to: f64,
}

/// How the sides of a break and the edge of a partial view are drawn
/// (ISO 128: thin, freehand or straight with zigzags).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BreakLine {
    #[default]
    Zigzag,
    Wavy,
    Straight,
    /// No line at all.
    None,
}

impl BreakLine {
    pub const ALL: [BreakLine; 4] = [
        BreakLine::Zigzag,
        BreakLine::Wavy,
        BreakLine::Straight,
        BreakLine::None,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "drw_break_zigzag",
        "drw_break_wavy",
        "drw_break_straight",
        "drw_break_none",
    ];

    /// The line from `a` to `b` with paper millimetres `mm` long.
    pub fn draw(self, a: DVec2, b: DVec2, mm: f64) -> Vec<Prim> {
        let Some(d) = (b - a).try_normalize() else {
            return Vec::new();
        };
        let len = a.distance(b);
        let at = |t: f64, off: f64| a + d * t + d.perp() * off;
        let points = match self {
            BreakLine::None => return Vec::new(),
            BreakLine::Straight => vec![a, b],
            BreakLine::Zigzag => {
                // One zigzag every 40 mm, in the middle of its stretch.
                let n = (len / (40.0 * mm)).round().max(1.0);
                let (w, h) = ((1.5 * mm).min(len / 6.0), (2.5 * mm).min(len / 4.0));
                let mut out = vec![a];
                for k in 0..n as usize {
                    let c = len * (k as f64 + 0.5) / n;
                    out.extend([
                        at(c - w, 0.0),
                        at(c - w / 3.0, h),
                        at(c + w / 3.0, -h),
                        at(c + w, 0.0),
                    ]);
                }
                out.push(b);
                out
            }
            BreakLine::Wavy => {
                let waves = (len / (9.0 * mm)).round().max(1.0);
                let parts = 12 * waves as usize;
                let off = |k: usize| {
                    let t = k as f64 / parts as f64 * waves * TAU;
                    mm * (0.7 * t.sin() + 0.25 * (0.6 * t).sin())
                };
                (0..=parts)
                    .map(|k| at(len * k as f64 / parts as f64, off(k)))
                    .collect()
            }
        };
        vec![Prim::Polyline {
            points,
            closed: false,
        }]
    }
}

/// The half of a view that is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Side {
    Left,
    Right,
    #[default]
    Top,
    Bottom,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];
    pub const KEYS: &'static [&'static str] = &[
        "drw_side_left",
        "drw_side_right",
        "drw_side_top",
        "drw_side_bottom",
    ];

    /// Towards what is kept.
    pub fn direction(self) -> DVec2 {
        match self {
            Side::Left => -DVec2::X,
            Side::Right => DVec2::X,
            Side::Top => DVec2::Y,
            Side::Bottom => -DVec2::Y,
        }
    }
}

/// A region of the view plane, model mm.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Region {
    /// One side of a line of symmetry: `at` is the line's place, along x
    /// for the left and right halves, along y for the others.
    Half {
        keep: Side,
        at: f64,
    },
    Circle {
        center: [f64; 2],
        radius: f64,
    },
    /// A closed outline through these points.
    Outline {
        points: Vec<[f64; 2]>,
    },
}

/// Longer than any view, model mm.
const FAR: f64 = 1e6;

impl Region {
    pub fn is_valid(&self) -> bool {
        match self {
            Region::Half { at, .. } => at.is_finite(),
            Region::Circle { center, radius } => {
                center.iter().all(|v| v.is_finite()) && radius.is_finite() && *radius > 0.0
            }
            Region::Outline { points } => {
                let p: Vec<DVec2> = points.iter().map(|p| DVec2::from_array(*p)).collect();
                p.len() >= 3
                    && p.iter().all(|p| p.is_finite())
                    && kangal_kernel::draw2d::signed_area(&p).abs() > 1e-9
            }
        }
    }

    /// The region; a half as a rectangle that ends `reach` from the origin.
    pub fn clip(&self, reach: f64) -> ClipRegion {
        match self {
            Region::Half { keep, at } => {
                let d = keep.direction();
                let line = d.abs() * *at;
                let along = d.perp() * reach;
                let deep = d * reach;
                ClipRegion::Polygon(vec![
                    line - along,
                    line + along,
                    line + along + deep,
                    line - along + deep,
                ])
            }
            Region::Circle { center, radius } => ClipRegion::Circle {
                center: DVec2::from_array(*center),
                radius: *radius,
            },
            Region::Outline { points } => {
                ClipRegion::Polygon(points.iter().map(|p| DVec2::from_array(*p)).collect())
            }
        }
    }

    /// Its outline as a polygon that ends `reach` from the origin.
    pub fn polygon(&self, reach: f64) -> Vec<DVec2> {
        match self.clip(reach) {
            ClipRegion::Polygon(p) => p,
            ClipRegion::Circle { center, radius } => (0..96)
                .map(|k| center + DVec2::from_angle(TAU * f64::from(k) / 96.0) * radius)
                .collect(),
        }
    }
}

/// What a view is limited to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    pub region: Region,
    /// Its edge is not drawn (the axis of a half, else the break line).
    #[serde(default, skip_serializing_if = "is_default")]
    pub no_edge: bool,
}

/// An outline inside which the view is cut open.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    pub region: Region,
    /// How far the cut lies behind the front of the part; absent: through
    /// the axis of the hole or round body under the outline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
}

/// What part of its model a view shows, and how.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct ViewShape {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breaks: Vec<ViewBreak>,
    /// How far the axes the breaks are along are turned from those of the
    /// view plane, degrees: for a part that lies aslant.
    #[serde(default, skip_serializing_if = "is_default")]
    pub turn: f64,
    /// Paper mm between the sides of a break; absent: [`BREAK_GAP`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub line: BreakLine,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<Limit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<Opening>,
}

impl ViewShape {
    pub fn is_default(&self) -> bool {
        is_default(self)
    }

    /// Is `border` of the cut-open view the line of a half opened: an axis,
    /// not a break line?
    pub fn halved_along(&self, border: &CachedPrim) -> bool {
        let CachedPrim::Polyline { points, .. } = border else {
            return false;
        };
        self.openings.iter().any(|o| match &o.region {
            Region::Half { keep, at } => {
                let across = keep.direction().abs();
                let off = |p: &[f64; 2]| (DVec2::from_array(*p).dot(across) - at).abs();
                points.iter().all(|p| off(p) < 1e-6)
            }
            _ => false,
        })
    }

    pub fn is_valid(&self) -> bool {
        self.breaks
            .iter()
            .all(|b| b.from.is_finite() && b.to.is_finite())
            && self.turn.is_finite()
            && self.gap.is_none_or(|g| g.is_finite() && g >= 0.0)
            && self.limit.iter().all(|l| l.region.is_valid())
            && self
                .openings
                .iter()
                .all(|o| o.region.is_valid() && o.depth.is_none_or(f64::is_finite))
    }
}

impl View {
    /// The shortened plane its breaks make.
    pub fn fold(&self) -> Fold {
        let s = &self.shape;
        if s.breaks.is_empty() {
            return Fold::default();
        }
        let along = |axis: BreakAxis| -> Vec<[f64; 2]> {
            let of = s.breaks.iter().filter(|b| b.axis == axis);
            of.map(|b| [b.from, b.to]).collect()
        };
        Fold::new(
            &along(BreakAxis::X),
            &along(BreakAxis::Y),
            s.gap.unwrap_or(BREAK_GAP) / self.scale.max(1e-9),
        )
        .turned(s.turn.to_radians())
    }

    /// The regions its drawing is cut to: a detail's own, and its limit.
    pub fn windows(&self) -> Vec<ClipRegion> {
        let own = self.kind.detail().map(|(_, _, region)| region);
        let limit = self.shape.limit.as_ref().map(|l| l.region.clip(FAR));
        own.into_iter().chain(limit).collect()
    }

    /// Is point `p` of its plane drawn, a miss of `tol` allowed?
    pub fn shows(&self, p: DVec2, tol: f64) -> bool {
        self.windows().iter().all(|w| {
            w.contains(p)
                || match w {
                    ClipRegion::Circle { center, radius } => p.distance(*center) <= radius + tol,
                    ClipRegion::Polygon(q) => (0..q.len()).any(|i| {
                        let (a, b) = (q[i], q[(i + 1) % q.len()]);
                        let d = b - a;
                        let t = ((p - a).dot(d) / d.length_squared().max(1e-300)).clamp(0.0, 1.0);
                        p.distance(a + d * t) <= tol
                    }),
                }
        })
    }

    /// What is drawn of `prim` of its plane, on the sheet.
    pub fn drawn(&self, prim: &Prim) -> Vec<Prim> {
        Drawn::of(self).place(prim)
    }
}

/// How the primitives of one view's plane come onto the sheet.
pub struct Drawn {
    windows: Vec<ClipRegion>,
    fold: Fold,
    scale: f64,
    at: DVec2,
}

impl Drawn {
    pub fn of(v: &View) -> Drawn {
        Drawn {
            windows: v.windows(),
            fold: v.fold(),
            scale: v.scale,
            at: v.position(),
        }
    }

    /// The parts of `prim` inside the windows, still in the view plane.
    pub fn within(&self, prim: &Prim) -> Vec<Prim> {
        self.windows.iter().fold(vec![prim.clone()], |parts, w| {
            parts.iter().flat_map(|p| p.clipped(w, true)).collect()
        })
    }

    pub fn place(&self, prim: &Prim) -> Vec<Prim> {
        self.within(prim)
            .iter()
            .flat_map(|p| self.fold.pieces(p))
            .map(|p| p.placed(self.scale, self.at))
            .collect()
    }

    /// `prim` broken as the view is, but not cut to its windows (the edge of
    /// a window itself).
    pub fn place_whole(&self, prim: &Prim) -> Vec<Prim> {
        self.fold
            .pieces(prim)
            .iter()
            .map(|p| p.placed(self.scale, self.at))
            .collect()
    }

    /// The break lines of the edges `prims`, and the edge of the limit, thin
    /// lines on the sheet; with the marks of a half view on its axis, whose
    /// line is the first of the second list.
    pub fn outlines(&self, v: &View, prims: &[Prim]) -> (Vec<Prim>, Vec<Prim>) {
        let line = v.shape.line;
        let on_sheet = |p: DVec2| p * self.scale + self.at;
        let inside: Vec<Prim> = prims.iter().flat_map(|p| self.within(p)).collect();
        let mut thin = Vec::new();
        for [a, b] in self.fold.cuts(inside.iter()) {
            let (a, b) = (on_sheet(a), on_sheet(b));
            let past = (b - a).normalize_or_zero() * 2.0;
            thin.extend(line.draw(a - past, b + past, 1.0));
        }
        let mut axis = Vec::new();
        let Some(limit) = v.shape.limit.as_ref().filter(|l| !l.no_edge) else {
            return (thin, axis);
        };
        let Some((lo, hi)) = crate::drawing_view::extent(v, None) else {
            return (thin, axis);
        };
        match &limit.region {
            Region::Half { keep, at } => {
                let d = keep.direction();
                let ends = [lo, hi].map(|p| {
                    let p = if d.x != 0.0 {
                        DVec2::new(*at, p.y)
                    } else {
                        DVec2::new(p.x, *at)
                    };
                    v.to_sheet(p)
                });
                let u = (ends[1] - ends[0]).normalize_or_zero();
                axis.push(Prim::Line {
                    a: ends[0] - u * 6.0,
                    b: ends[1] + u * 6.0,
                });
                // Two short strokes across each end say it is symmetrical
                // (ISO 128).
                for (end, out) in [(ends[0], -u), (ends[1], u)] {
                    for k in [3.0, 4.5] {
                        let c = end + out * k;
                        thin.push(Prim::Line {
                            a: c - u.perp() * 2.0,
                            b: c + u.perp() * 2.0,
                        });
                    }
                }
            }
            Region::Circle { center, radius } => thin.extend(self.place_whole(&Prim::Circle {
                center: DVec2::from_array(*center),
                radius: *radius,
            })),
            Region::Outline { points } => {
                // Only across the part: beyond it nothing was cut.
                let Some((lo, hi)) = crate::drawing_view::projected_box(v) else {
                    return (thin, axis);
                };
                let m = DVec2::splat(1.0 / self.scale.max(1e-9));
                let (lo, hi) = (lo - m, hi + m);
                let part = ClipRegion::Polygon(vec![
                    lo,
                    DVec2::new(hi.x, lo.y),
                    hi,
                    DVec2::new(lo.x, hi.y),
                ]);
                let n = points.len();
                // Few points: straight sides, each with its own break line.
                let sides: Vec<Prim> = if n <= 12 {
                    (0..n)
                        .map(|i| Prim::Line {
                            a: DVec2::from_array(points[i]),
                            b: DVec2::from_array(points[(i + 1) % n]),
                        })
                        .collect()
                } else {
                    let ring = points.iter().chain([&points[0]]);
                    vec![Prim::Polyline {
                        points: ring.map(|p| DVec2::from_array(*p)).collect(),
                        closed: false,
                    }]
                };
                for p in sides.iter().flat_map(|s| s.clipped(&part, true)) {
                    for placed in self.place_whole(&p) {
                        match placed {
                            Prim::Line { a, b } => thin.extend(line.draw(a, b, 1.0)),
                            other => thin.push(other),
                        }
                    }
                }
            }
        }
        (thin, axis)
    }
}

/// A smooth closed outline through `points`: eight points a stretch of a
/// curve that passes through each (how a freehand line is drawn).
pub fn rounded(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    const PARTS: usize = 8;
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let p = |i: usize| DVec2::from_array(points[i % n]);
    let mut out = Vec::with_capacity(PARTS * n);
    for i in 0..n {
        let (a, b, c, d) = (p(i + n - 1), p(i), p(i + 1), p(i + 2));
        for k in 0..PARTS {
            let t = k as f64 / PARTS as f64;
            let (u, v) = ((c - a) / 2.0, (d - b) / 2.0);
            let (t2, t3) = (t * t, t * t * t);
            let q = b * (2.0 * t3 - 3.0 * t2 + 1.0)
                + u * (t3 - 2.0 * t2 + t)
                + c * (3.0 * t2 - 2.0 * t3)
                + v * (t3 - t2);
            out.push(q.to_array());
        }
    }
    out
}
