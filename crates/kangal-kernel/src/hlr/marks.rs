// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dress-up a view generates from the 3D: axis lines of cylinders and
//! cones seen side-on, centre marks of circles seen face-on, and cosmetic
//! threads (ISO 6410).

use super::model::Model;
use super::outline::Path;
use super::paths::{sample, Piece};
use super::split::{intervals, prim};
use super::{EdgeKind, HlrError, HlrOptions, ViewFrame};
use crate::curve::{Circle, Curve, Line};
use crate::draw2d::Prim;
use crate::surface::Surface;
use crate::transform::Transform;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

/// What an [`AxisMark`] marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    /// The axis of a cylinder or cone seen side-on: one line.
    Axis,
    /// The centre of a circle seen face-on: two crossing lines along the
    /// view's axes.
    Center,
}

/// An axis line or a centre mark, in view-plane millimetres, to be drawn
/// with the chain pen.
#[derive(Clone, Debug, PartialEq)]
pub struct AxisMark {
    pub kind: MarkKind,
    /// The lines (`Prim::Line`): one for an axis, two for a centre mark.
    pub lines: Vec<Prim>,
    /// The centre of the circle, or the middle of the axis line.
    pub center: DVec2,
    /// The radius of the circle or of the face (the largest of those
    /// merged into the mark).
    pub radius: f64,
    /// The solid and the face (axis) or edge (centre) it comes from: the
    /// first of those merged.
    pub source: (usize, usize),
}

/// A threaded cylinder, as hole and thread features define it (core
/// passes the features' threads, placed in model space).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadCylinder {
    /// On the axis, where the thread starts (the top of a tapped hole).
    pub origin: DVec3,
    /// Unit, from `origin` along the thread.
    pub axis: DVec3,
    /// How far the thread goes along `axis`.
    pub length: f64,
    /// The nominal (major) diameter.
    pub diameter: f64,
    pub pitch: f64,
    /// A tapped hole (internal) or a threaded shaft (external).
    pub internal: bool,
}

impl ThreadCylinder {
    /// The diameter drawn with the thin line (ISO 6410): the major one of a
    /// tapped hole, the minor one of a shaft (ISO 68-1 basic profile,
    /// `d − 1.082532·P`).
    pub fn thin_diameter(&self) -> f64 {
        if self.internal {
            self.diameter
        } else {
            self.diameter - 1.082_532 * self.pitch
        }
    }

    /// The thread moved with its part (a product instance).
    pub fn transformed(&self, t: &Transform) -> ThreadCylinder {
        ThreadCylinder {
            origin: t.point(self.origin),
            axis: t.direction(self.axis),
            ..*self
        }
    }
}

/// One thin line of a cosmetic thread.
#[derive(Clone, Debug, PartialEq)]
pub struct ThreadLine {
    pub prim: Prim,
    pub visible: bool,
    /// Index into the threads passed in.
    pub thread: usize,
}

/// Cosines for "parallel to the view" and "square to it".
const ALONG: f64 = 1.0 - 1e-9;
const ACROSS: f64 = 1e-6;

/// The axes of cylinders and cones seen side-on (axis in the view plane)
/// that go at least half round (holes and shafts, not fillets), over the
/// face's extent with `overshoot` past each end; coaxial faces share one
/// line. The centres of the circles seen face-on that are whole or rim a
/// cylinder or cone of the same kind; concentric circles share one mark,
/// `overshoot` past the largest.
pub(super) fn axes(m: &Model, frame: &ViewFrame, overshoot: f64) -> Vec<AxisMark> {
    let look = frame.look();
    let tol = 1e-6 * m.diag.max(1.0);
    // (2D line start, end, radius, source)
    let mut lines: Vec<(DVec2, DVec2, f64, (usize, usize))> = Vec::new();
    let mut centers: Vec<(DVec2, f64, (usize, usize))> = Vec::new();
    for (si, s) in m.solids.iter().enumerate() {
        let id = m.ids[si];
        let mut rims: Vec<(DVec3, DVec3)> = Vec::new();
        for (fi, f) in s.faces.iter().enumerate() {
            let Some((o, z, r)) = revolution(&f.surface) else {
                continue;
            };
            let Some(chart) = &m.charts[si][fi] else {
                continue;
            };
            if chart.hi.x - chart.lo.x < PI - 1e-6 {
                continue;
            }
            rims.push((o, z));
            if z.dot(look).abs() > ACROSS {
                continue;
            }
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for ce in f.loops.iter().flatten() {
                let e = &s.edges[ce.edge];
                for k in 0..=16 {
                    let t = (e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 16.0) - o).dot(z);
                    lo = lo.min(t);
                    hi = hi.max(t);
                }
            }
            if hi - lo > tol {
                let a = frame.to_plane(o + z * lo);
                let b = frame.to_plane(o + z * hi);
                lines.push((a, b, r, (id, fi)));
            }
        }
        for (ei, e) in s.edges.iter().enumerate() {
            let Curve::Circle(c) = &e.curve else {
                continue;
            };
            if c.normal().dot(look).abs() < ALONG {
                continue;
            }
            let rim = rims.iter().any(|(o, z)| {
                z.cross(c.normal()).length() < 1e-9 && (c.center - o).reject_from(*z).length() < tol
            });
            if e.is_closed() || rim {
                centers.push((frame.to_plane(c.center), c.radius, (id, ei)));
            }
        }
    }
    let mut out = Vec::new();
    // Coaxial axis lines: one line over their union (pieces that do not
    // overlap stay apart).
    let mut used = vec![false; lines.len()];
    for i in 0..lines.len() {
        if used[i] {
            continue;
        }
        let (a, b, _, src) = lines[i];
        let dir = (b - a).normalize();
        let on = |p: DVec2| (p - a).perp_dot(dir).abs() < tol;
        let mut spans: Vec<(f64, f64, f64)> = Vec::new();
        for j in i..lines.len() {
            let (c, d, r, _) = lines[j];
            if !used[j] && on(c) && on(d) {
                used[j] = true;
                let (s, t) = ((c - a).dot(dir), (d - a).dot(dir));
                spans.push((s.min(t), s.max(t), r));
            }
        }
        spans.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut joined: Vec<(f64, f64, f64)> = Vec::new();
        for sp in spans {
            match joined.last_mut() {
                Some(l) if sp.0 <= l.1 + 2.0 * overshoot => {
                    l.1 = l.1.max(sp.1);
                    l.2 = l.2.max(sp.2);
                }
                _ => joined.push(sp),
            }
        }
        for (s, t, r) in joined {
            let (p, q) = (a + dir * (s - overshoot), a + dir * (t + overshoot));
            out.push(AxisMark {
                kind: MarkKind::Axis,
                lines: vec![Prim::Line { a: p, b: q }],
                center: 0.5 * (p + q),
                radius: r,
                source: src,
            });
        }
    }
    let mut used = vec![false; centers.len()];
    for i in 0..centers.len() {
        if used[i] {
            continue;
        }
        let (c, _, src) = centers[i];
        let mut r = 0.0f64;
        for j in i..centers.len() {
            if !used[j] && centers[j].0.distance(c) < tol {
                used[j] = true;
                r = r.max(centers[j].1);
            }
        }
        let h = r + overshoot;
        out.push(AxisMark {
            kind: MarkKind::Center,
            lines: vec![
                Prim::Line {
                    a: c - DVec2::X * h,
                    b: c + DVec2::X * h,
                },
                Prim::Line {
                    a: c - DVec2::Y * h,
                    b: c + DVec2::Y * h,
                },
            ],
            center: c,
            radius: r,
            source: src,
        });
    }
    out
}

/// Axis point, unit axis and radius of a cylinder or cone.
pub(super) fn revolution(s: &Surface) -> Option<(DVec3, DVec3, f64)> {
    match s {
        Surface::Cylinder(c) => Some((c.frame.origin, c.frame.z, c.radius)),
        Surface::Cone(c) => Some((c.frame.origin, c.frame.z, c.radius)),
        _ => None,
    }
}

/// The thin lines of the threads (ISO 6410). Seen along the axis: three
/// quarters of the thin circle at the end toward the eye, open in the upper
/// right quadrant (from 100° to 10°). Seen side-on: the two thin lines
/// along the thread. Threads seen at any other angle draw nothing. A
/// tapped hole's lines lie in the material and are hidden unless the view
/// cuts through it (a section); a shaft's are seen where its surface in
/// front of them is.
pub(super) fn threads(
    m: &Model,
    threads: &[ThreadCylinder],
    frame: &ViewFrame,
    opts: &HlrOptions,
) -> Result<Vec<ThreadLine>, HlrError> {
    let toward = m.toward;
    let mut out = Vec::new();
    for (k, th) in threads.iter().enumerate() {
        let z = th.axis.normalize_or_zero();
        let r = 0.5 * th.thin_diameter();
        if z == DVec3::ZERO || !(r > 0.0) || !(th.length > 0.0) {
            continue;
        }
        let end = th.origin + z * th.length;
        let mut pieces: Vec<Piece> = Vec::new();
        let piece = |path: Path, t0: f64, t1: f64, lift: DVec3| {
            let samples = sample(&path, t0, t1, m.chord);
            Piece {
                path,
                t0,
                t1,
                closed: false,
                kind: EdgeKind::Sharp,
                source: None,
                face: None,
                samples,
                turns: Vec::new(),
                lift,
            }
        };
        if z.dot(toward).abs() > ALONG {
            let near = if th.origin.dot(toward) >= end.dot(toward) {
                th.origin
            } else {
                end
            };
            let circle = Circle {
                center: near,
                x: frame.x,
                y: frame.y,
                radius: r,
            };
            pieces.push(piece(
                Path::Curve(Curve::Circle(circle)),
                100f64.to_radians(),
                10f64.to_radians() + TAU,
                DVec3::ZERO,
            ));
        } else if z.dot(toward).abs() < ACROSS {
            let w = toward.cross(z).normalize();
            let rise = if th.internal {
                0.0
            } else {
                (0.25 * th.diameter * th.diameter - r * r).max(0.0).sqrt()
            };
            for side in [1.0, -1.0] {
                let a = th.origin + w * (side * r);
                let line = Curve::Line(Line { origin: a, dir: z });
                pieces.push(piece(Path::Curve(line), 0.0, th.length, toward * rise));
            }
        }
        for p in &pieces {
            for (ta, tb, visible) in intervals(m, p, &[]) {
                if !visible && !opts.hidden {
                    continue;
                }
                if let Some(prim) = prim(m, p, ta, tb, frame) {
                    out.push(ThreadLine {
                        prim,
                        visible,
                        thread: k,
                    });
                }
            }
        }
    }
    Ok(out)
}
