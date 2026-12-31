// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketcher tools defined by one to three indicated points (the Profile
//! group besides Line, Rectangle, Circle and Profile): Point, the three arc
//! tools, Three Point Circle, Centered and Oriented Rectangle, Elongated Hole,
//! Cylindrical Elongated Hole, Polygon (a regular polygon of 3 to 64
//! sides) and Ellipse (centre, end of the major semi-axis, a point of the
//! ellipse).
//!
//! Like `TwoPoint` they show live fields for the point they wait for, honour
//! typed values, add coincidences with the points the clicks snapped to, make
//! typed dimensions into constraints and create everything in one undo step.
//! Each tool adds the constraints that keep its shape (closing coincidences,
//! tangencies, parallelism).

use super::sketch_tools::{
    drop_contradicted, met, point_at, polar, typed_value, ANGLE, EPS, H, HEIGHT, LENGTH, RADIUS, V,
    WIDTH,
};
use crate::command::{
    Carried, Command, Cx, Field, FieldValue, Flow, LiveField, Request, ToolMemory, ToolSettings,
};
use crate::constrain::on_current_branch;
use crate::sketch::{ConstraintKind, ElementId, ElementRole, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_kernel::profile::arc_sweep;
use std::f64::consts::{PI, TAU};

/// The swept angle of an arc drawn from its centre (signed: positive
/// counter-clockwise).
pub(super) const SWEEP: &str = "lf_sweep";
/// Ellipse: the major and minor semi-axes (the value fields "Major
/// radius" and "Minor radius").
pub(super) const MAJOR: &str = "lf_major";
pub(super) const MINOR: &str = "lf_minor";

/// Polygon's settings rows (also their i18n label keys).
const SIDES: &str = "polygon_sides";
const BASE: &str = "polygon_base";
const CONSTRAIN: &str = "polygon_constrain";
/// The options of the `BASE` row: the second click is a corner / the middle
/// of a side.
const BASES: [&str; 2] = ["polygon_inscribed", "polygon_circumscribed"];
/// The fewest and most sides a polygon has.
pub const MIN_SIDES: usize = 3;
pub const MAX_SIDES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A sketch point.
    Point,
    /// Three Point Arc: start, a point on the arc, end.
    Arc3,
    /// Three Point Arc Starting With Limits: start, end, a point on the arc.
    ArcLimits,
    /// Arc: centre, start, end (the end sets the angle only).
    ArcCenter,
    /// Three Point Circle.
    Circle3,
    /// Centered Rectangle: centre, corner.
    CenteredRect,
    /// Oriented Rectangle: two corners of the first side, then the width.
    OrientedRect,
    /// Parallelogram: two corners of the first side, then the third
    /// corner (the fourth makes the opposite sides parallel).
    Parallelogram,
    /// Elongated Hole: the two centres, then the radius.
    ElongatedHole,
    /// Cylindrical Elongated Hole: the centre of the arc the slot follows,
    /// the arc's start (radius and start angle), its end (the sweep), then a
    /// point that sets the radius of the ends (half the width).
    CylindricalHole,
    /// Polygon: centre, then a corner (inscribed) or the middle of a side
    /// (circumscribed).
    Polygon,
    /// Ellipse: centre, the end of the major semi-axis (its length and
    /// direction), then a point the ellipse passes through (the minor
    /// semi-axis).
    Ellipse,
    /// Keyhole Profile: the centre of the large arc, the centre of the
    /// small one, then a point that sets the small radius (half the slot's
    /// width) and one that sets the large radius.
    Keyhole,
}

impl Kind {
    fn id(self) -> &'static str {
        match self {
            Kind::Point => "point",
            Kind::Arc3 => "arc_3pt",
            Kind::ArcLimits => "arc_3pt_limits",
            Kind::ArcCenter => "arc",
            Kind::Circle3 => "circle_3pt",
            Kind::CenteredRect => "rectangle_centered",
            Kind::OrientedRect => "rectangle_oriented",
            Kind::Parallelogram => "parallelogram",
            Kind::ElongatedHole => "elongated_hole",
            Kind::CylindricalHole => "cylindrical_elongated_hole",
            Kind::Polygon => "polygon",
            Kind::Ellipse => "ellipse",
            Kind::Keyhole => "keyhole_profile",
        }
    }

    /// The number of points that define the shape.
    fn needed(self) -> usize {
        match self {
            Kind::Point => 1,
            Kind::CenteredRect | Kind::Polygon => 2,
            Kind::CylindricalHole | Kind::Keyhole => 4,
            _ => 3,
        }
    }
}

pub struct Clicks {
    kind: Kind,
    /// The points indicated so far (typed values applied).
    pts: Vec<DVec2>,
    /// The sketch point each of them snapped to.
    snaps: Vec<Option<Ref>>,
    cursor: DVec2,
    /// Values typed for the point being defined: (field key, value).
    locks: Vec<(&'static str, f64)>,
    /// Values typed for earlier points, kept to become dimensions: (index
    /// of the point, field key, value).
    typed: Vec<(usize, &'static str, f64)>,
    /// Arc from its centre: the signed angle the cursor turned through since
    /// the start point, so the arc runs the way the cursor went.
    turned: f64,
    last_dir: f64,
    /// Cylindrical Elongated Hole: the signed sweep of the centre-line arc,
    /// fixed when its end is indicated.
    swept: f64,
    /// Polygon: the number of sides.
    sides: usize,
    /// Polygon: the second click is the middle of a side, not a corner.
    circumscribed: bool,
    /// Polygon: add the constraints that keep the shape (a construction
    /// circle, equal sides); off draws plain closed lines.
    constrain_shape: bool,
    /// Rectangles: the radius of their corners; 0: sharp.
    rounded: f64,
}

/// The centre of the circle through three points; `None` when they are
/// (nearly) in line.
pub(super) fn circumcenter(a: DVec2, b: DVec2, c: DVec2) -> Option<DVec2> {
    let (ab, ac) = (b - a, c - a);
    let d = 2.0 * ab.perp_dot(ac);
    let scale = ab.length_squared().max(ac.length_squared());
    if d.abs() <= 1.0e-9 * scale || scale == 0.0 {
        return None;
    }
    let (lb, lc) = (ab.length_squared(), ac.length_squared());
    Some(a + DVec2::new(ac.y * lb - ab.y * lc, ab.x * lc - ac.x * lb) / d)
}

/// The arc from `a` through `m` to `b`: (centre, start, end) of the
/// counter-clockwise arc, and whether `a` is its end (the arc runs from `b`).
pub(super) fn arc_through_points(a: DVec2, m: DVec2, b: DVec2) -> Option<(SketchEntity, bool)> {
    let center = circumcenter(a, m, b)?;
    if arc_sweep(center, a, m) < arc_sweep(center, a, b) {
        Some((
            SketchEntity::Arc {
                center,
                start: a,
                end: b,
            },
            false,
        ))
    } else {
        Some((
            SketchEntity::Arc {
                center,
                start: b,
                end: a,
            },
            true,
        ))
    }
}

/// The minor semi-axis of the ellipse with centre `c` and major semi-axis
/// end `m` that passes through `p`: the ellipse through the point while it
/// lies within the major semi-axis, otherwise the point's distance from the
/// major axis (as if it were on the minor axis). `None` when the point is on
/// the major axis or the ellipse would have no size.
pub(super) fn ellipse_minor(c: DVec2, m: DVec2, p: DVec2) -> Option<f64> {
    let a = c.distance(m);
    let (u, n) = frame(c, m)?;
    let (x, y) = ((p - c).dot(u), (p - c).dot(n));
    let k = 1.0 - (x / a).powi(2);
    let b = if k > 0.01 {
        y.abs() / k.sqrt()
    } else {
        y.abs()
    };
    (b > 1.0e-9 * a).then_some(b)
}

/// Unit direction and its left normal of `a -> b`, if they differ.
fn frame(a: DVec2, b: DVec2) -> Option<(DVec2, DVec2)> {
    let d = (b - a).try_normalize()?;
    Some((d, d.perp()))
}

fn lines_through(p: &[DVec2]) -> Vec<SketchEntity> {
    (0..p.len())
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % p.len()],
        })
        .collect()
}

/// The arc around `c` from `s` swept through the signed angle `sweep` to
/// `e`, stored counter-clockwise; `None` when it has no length or closes.
fn centre_arc(c: DVec2, s: DVec2, e: DVec2, sweep: f64) -> Option<SketchEntity> {
    if c == s || sweep.abs() <= 1.0e-9 || sweep.abs() >= TAU - 1.0e-9 {
        return None;
    }
    let (start, end) = if sweep > 0.0 { (s, e) } else { (e, s) };
    Some(SketchEntity::Arc {
        center: c,
        start,
        end,
    })
}

/// Cylindrical Elongated Hole: the slot along the arc around `c` from `s`
/// swept through `sweep` (signed) to `e`, with ends of the radius that puts
/// `w` on its outline. The curves, all counter-clockwise: the outer arc, the
/// end at the counter-clockwise end of the centre line, the inner arc, the
/// end at the other end; as construction helpers the centre-line arc and
/// its radius to the start (see `constrain`).
/// The error is the text key of why the points make no slot.
fn cylindrical_slot(
    c: DVec2,
    s: DVec2,
    e: DVec2,
    sweep: f64,
    w: DVec2,
) -> Result<Made, &'static str> {
    let radius = c.distance(s);
    let Some(axis) = centre_arc(c, s, e, sweep) else {
        return Err("prompt_hole_radius");
    };
    let SketchEntity::Arc {
        start: p1, end: p2, ..
    } = axis
    else {
        unreachable!()
    };
    let r = (c.distance(w) - radius).abs();
    if r <= 1.0e-9 * radius {
        return Err("prompt_hole_radius");
    }
    if r >= radius * (1.0 - 1.0e-9) {
        return Err("err_cyl_hole_width");
    }
    // Where the centre line leaves a gap under half a turn, the ends must
    // not meet across it.
    let gap = TAU - sweep.abs();
    if gap < PI && radius * (gap / 2.0).sin() <= r * (1.0 + 1.0e-9) {
        return Err("err_cyl_hole_ends");
    }
    let (u1, u2) = ((p1 - c) / radius, (p2 - c) / radius);
    let (outer, inner) = (radius + r, radius - r);
    Ok(Made::new(vec![
        SketchEntity::Arc {
            center: c,
            start: c + u1 * outer,
            end: c + u2 * outer,
        },
        SketchEntity::Arc {
            center: p2,
            start: p2 + u2 * r,
            end: p2 - u2 * r,
        },
        SketchEntity::Arc {
            center: c,
            start: c + u1 * inner,
            end: c + u2 * inner,
        },
        SketchEntity::Arc {
            center: p1,
            start: p1 - u1 * r,
            end: p1 + u1 * r,
        },
    ])
    .helper(axis)
    .helper(SketchEntity::Line { a: c, b: p1 }))
}

/// Keyhole Profile: the large arc around `c1` of radius `big`, the small
/// half circle around `c2` of radius `small`, joined by two lines parallel
/// to `c1 -> c2`. The curves, in a closed chain: the line on the right of
/// the axis (towards the small end), the small arc, the line on the left,
/// the large arc; as a construction helper the axis `c1 -> c2`. The error is
/// the text key of why the sizes make no keyhole.
fn keyhole(c1: DVec2, c2: DVec2, small: f64, big: f64) -> Result<Made, &'static str> {
    let Some((u, n)) = frame(c1, c2) else {
        return Err("prompt_keyhole_small");
    };
    if small <= 1.0e-9 {
        return Err("prompt_keyhole_small_radius");
    }
    if big <= small * (1.0 + 1.0e-9) {
        return Err("err_keyhole_large_radius");
    }
    // Where the lines meet the large circle, along the axis from c1.
    let h = (big * big - small * small).sqrt();
    if h >= c1.distance(c2) * (1.0 - 1.0e-9) {
        return Err("err_keyhole_centres");
    }
    let (right, left) = (c2 - n * small, c2 + n * small);
    let (big_left, big_right) = (c1 + u * h + n * small, c1 + u * h - n * small);
    Ok(Made::new(vec![
        SketchEntity::Line {
            a: big_right,
            b: right,
        },
        SketchEntity::Arc {
            center: c2,
            start: right,
            end: left,
        },
        SketchEntity::Line {
            a: left,
            b: big_left,
        },
        SketchEntity::Arc {
            center: c1,
            start: big_left,
            end: big_right,
        },
    ])
    .helper(SketchEntity::Line { a: c1, b: c2 }))
}

/// What the geometry of a shape is made of, with the roles that differ from
/// the drawing role (construction helpers).
struct Made {
    curves: Vec<(SketchEntity, Option<ElementRole>)>,
}

impl Made {
    fn new(curves: Vec<SketchEntity>) -> Made {
        Made {
            curves: curves.into_iter().map(|c| (c, None)).collect(),
        }
    }

    fn helper(mut self, curve: SketchEntity) -> Made {
        self.curves.push((curve, Some(ElementRole::Construction)));
        self
    }
}

impl Clicks {
    pub fn new(kind: Kind) -> Self {
        Clicks {
            kind,
            pts: Vec::new(),
            snaps: Vec::new(),
            cursor: DVec2::ZERO,
            locks: Vec::new(),
            typed: Vec::new(),
            turned: 0.0,
            last_dir: 0.0,
            swept: 0.0,
            sides: 6,
            circumscribed: false,
            constrain_shape: true,
            rounded: 0.0,
        }
    }

    /// One of the rectangles, or the parallelogram, with the corners used
    /// last.
    pub fn rectangle(kind: Kind, memory: &ToolMemory) -> Self {
        Clicks {
            rounded: memory.rectangle_radius,
            ..Self::new(kind)
        }
    }

    /// Does the shape have four corners that can be round?
    fn has_corners(&self) -> bool {
        matches!(
            self.kind,
            Kind::CenteredRect | Kind::OrientedRect | Kind::Parallelogram
        )
    }

    /// Polygon with the settings the user chose last.
    pub fn polygon(memory: &ToolMemory) -> Self {
        Clicks {
            sides: memory.polygon_sides.clamp(MIN_SIDES, MAX_SIDES),
            circumscribed: memory.polygon_circumscribed,
            ..Self::new(Kind::Polygon)
        }
    }

    /// The corners of the polygon with centre `c` whose second click is `v`,
    /// and the radius of its circumscribed circle. Corner 0 is `v` itself
    /// (inscribed) or half a side before the middle `v` of side 0.
    fn polygon_corners(&self, c: DVec2, v: DVec2) -> (Vec<DVec2>, f64) {
        let n = self.sides as f64;
        let (first, r) = if self.circumscribed {
            let k = (PI / n).cos();
            (
                DVec2::from_angle(-PI / n).rotate(v - c) / k,
                c.distance(v) / k,
            )
        } else {
            (v - c, c.distance(v))
        };
        let corners = (0..self.sides)
            .map(|k| c + DVec2::from_angle(k as f64 * TAU / n).rotate(first))
            .collect();
        (corners, r)
    }

    /// What the first click of this tool stands for, for a switch of mode.
    fn first_role(&self) -> Option<&'static str> {
        match self.kind {
            // The modes of a rectangle share one role, and so do those of a
            // circle: the first click is where the shape is anchored, whether
            // it is a corner or the centre (the next clicks reshape it). An
            // arc's centre is not on the arc, so Arc keeps its own role; the
            // two arcs by points share the start.
            Kind::CenteredRect | Kind::OrientedRect | Kind::Parallelogram => Some("rect"),
            Kind::Circle3 => Some("circle"),
            Kind::ArcCenter | Kind::Polygon | Kind::Ellipse => Some("center"),
            Kind::Arc3 | Kind::ArcLimits => Some("start"),
            Kind::Point | Kind::ElongatedHole | Kind::CylindricalHole | Kind::Keyhole => None,
        }
    }

    fn lock(&self, key: &str) -> Option<f64> {
        self.locks.iter().find(|l| l.0 == key).map(|l| l.1)
    }

    fn typed(&self, key: &str) -> Option<f64> {
        self.typed.iter().find(|l| l.1 == key).map(|l| l.2)
    }

    /// The value typed into `key` for point number `stage`.
    fn typed_at(&self, stage: usize, key: &str) -> Option<f64> {
        self.typed
            .iter()
            .find(|l| l.0 == stage && l.1 == key)
            .map(|l| l.2)
    }

    /// Keeps the values typed for the point just indicated.
    fn keep_typed(&mut self) {
        let stage = self.stage() - 1;
        let locks = std::mem::take(&mut self.locks);
        self.typed
            .extend(locks.into_iter().map(|(key, value)| (stage, key, value)));
    }

    /// Does the cursor set the end of an arc swept from its centre (the
    /// sweep follows the way the cursor turns)?
    fn sweeping(&self) -> bool {
        matches!(self.kind, Kind::ArcCenter | Kind::CylindricalHole) && self.stage() == 2
    }

    fn stage(&self) -> usize {
        self.pts.len()
    }

    /// The keys of the live fields of the current state, in display order: H
    /// and V first, the order of the value fields.
    fn keys(&self) -> &'static [&'static str] {
        match (self.kind, self.stage()) {
            (_, 0) => &[H, V],
            (Kind::ArcCenter | Kind::Polygon | Kind::CylindricalHole, 1) => &[H, V, RADIUS, ANGLE],
            (Kind::ArcCenter, _) | (Kind::CylindricalHole, 2) => &[H, V, SWEEP],
            (Kind::CylindricalHole, _) => &[H, V, RADIUS],
            (Kind::CenteredRect, _) => &[H, V, WIDTH, HEIGHT],
            (Kind::OrientedRect | Kind::ElongatedHole | Kind::Parallelogram, 1) => {
                &[H, V, LENGTH, ANGLE]
            }
            (Kind::OrientedRect, _) => &[H, V, HEIGHT],
            (Kind::ElongatedHole, _) => &[H, V, RADIUS],
            (Kind::Ellipse, 1) => &[H, V, MAJOR, ANGLE],
            (Kind::Keyhole, 1) => &[H, V, LENGTH, ANGLE],
            (Kind::Keyhole, _) => &[H, V, RADIUS],
            (Kind::Ellipse, _) => &[H, V, MINOR],
            _ => &[H, V],
        }
    }

    /// The signed sweep of the arc from its centre ending in the direction of
    /// `p`: the way the cursor turned, or the sign of a typed sweep.
    fn sweep_to(&self, p: DVec2) -> f64 {
        let (c, s) = (self.pts[0], self.pts[1]);
        let ccw = arc_sweep(c, s, p);
        let forward = self.lock(SWEEP).map_or(self.turned >= 0.0, |v| v > 0.0);
        if forward || ccw == 0.0 {
            ccw
        } else {
            ccw - TAU
        }
    }

    /// Where a click at `cursor` would put the point, with the typed values
    /// applied.
    fn resolve(&self, cursor: DVec2) -> DVec2 {
        let (x, y) = (self.lock(H), self.lock(V));
        let q = DVec2::new(x.unwrap_or(cursor.x), y.unwrap_or(cursor.y));
        let p = &self.pts;
        match (self.kind, p.len()) {
            (_, 0) => q,
            (Kind::ArcCenter | Kind::Polygon | Kind::CylindricalHole, 1) => {
                polar(p[0], cursor, (x, y), (self.lock(RADIUS), self.lock(ANGLE)))
            }
            (Kind::CylindricalHole, 3) => {
                // A typed radius of the ends puts the point that far from the
                // centre-line arc, on the side of the cursor.
                let (c, r) = (p[0], p[0].distance(p[1]));
                match (self.lock(RADIUS), (q - c).try_normalize()) {
                    (Some(e), Some(d)) => {
                        let side = if q.distance(c) >= r { 1.0 } else { -1.0 };
                        c + d * (r + side * e)
                    }
                    _ => q,
                }
            }
            (Kind::ArcCenter, _) | (Kind::CylindricalHole, _) => {
                let (c, s) = (p[0], p[1]);
                let r = s.distance(c);
                let a = match self.lock(SWEEP) {
                    Some(v) => (s - c).to_angle() + v,
                    None => (q - c).to_angle(),
                };
                c + DVec2::from_angle(a) * r
            }
            (Kind::OrientedRect | Kind::ElongatedHole | Kind::Parallelogram, 1) => {
                polar(p[0], cursor, (x, y), (self.lock(LENGTH), self.lock(ANGLE)))
            }
            (Kind::Ellipse, 1) => polar(p[0], cursor, (x, y), (self.lock(MAJOR), self.lock(ANGLE))),
            (Kind::Keyhole, 1) => {
                polar(p[0], cursor, (x, y), (self.lock(LENGTH), self.lock(ANGLE)))
            }
            (Kind::Keyhole, _) => {
                // A typed radius puts the point that far from its centre
                // (the small one, then the large), across the axis on the
                // side of the cursor.
                let (c, other) = if p.len() == 2 {
                    (p[1], p[0])
                } else {
                    (p[0], p[1])
                };
                let Some((_, n)) = frame(other, c) else {
                    return q;
                };
                match self.lock(RADIUS) {
                    Some(r) => {
                        let side = if (q - c).dot(n) >= 0.0 { 1.0 } else { -1.0 };
                        c + n * side * r
                    }
                    None => q,
                }
            }
            (Kind::Ellipse, _) => {
                // A typed minor semi-axis puts the point on the minor axis,
                // on the side of the cursor.
                let Some((_, n)) = frame(p[0], p[1]) else {
                    return q;
                };
                match self.lock(MINOR) {
                    Some(b) => {
                        let side = if (q - p[0]).dot(n) >= 0.0 { 1.0 } else { -1.0 };
                        p[0] + n * side * b
                    }
                    None => q,
                }
            }
            (Kind::CenteredRect, _) => {
                let c = p[0];
                let side = |a: f64, b: f64| if a >= b { 1.0 } else { -1.0 };
                DVec2::new(
                    x.or_else(|| {
                        self.lock(WIDTH)
                            .map(|w| c.x + side(cursor.x, c.x) * w / 2.0)
                    })
                    .unwrap_or(cursor.x),
                    y.or_else(|| {
                        self.lock(HEIGHT)
                            .map(|h| c.y + side(cursor.y, c.y) * h / 2.0)
                    })
                    .unwrap_or(cursor.y),
                )
            }
            (Kind::OrientedRect, _) | (Kind::ElongatedHole, _) => {
                let key = if self.kind == Kind::OrientedRect {
                    HEIGHT
                } else {
                    RADIUS
                };
                let Some((d, n)) = frame(p[0], p[1]) else {
                    return q;
                };
                match self.lock(key) {
                    Some(h) => {
                        let across = (q - p[0]).dot(n);
                        let side = if across >= 0.0 { 1.0 } else { -1.0 };
                        p[0] + d * (q - p[0]).dot(d) + n * side * h
                    }
                    None => q,
                }
            }
            _ => q,
        }
    }

    /// Do the typed values fix the point completely?
    fn determined(&self) -> bool {
        let has = |k| self.lock(k).is_some();
        if has(H) && has(V) {
            return true;
        }
        match (self.kind, self.stage()) {
            (_, 0) => false,
            (Kind::ArcCenter | Kind::Polygon | Kind::CylindricalHole, 1) => {
                has(RADIUS) && has(ANGLE)
            }
            (Kind::ArcCenter, _) | (Kind::CylindricalHole, 2) => has(SWEEP),
            (Kind::CylindricalHole, _) => has(RADIUS),
            (Kind::CenteredRect, _) => has(WIDTH) && has(HEIGHT),
            (Kind::OrientedRect | Kind::ElongatedHole | Kind::Parallelogram, 1) => {
                has(LENGTH) && has(ANGLE)
            }
            (Kind::OrientedRect, _) => has(HEIGHT),
            (Kind::ElongatedHole, _) => has(RADIUS),
            (Kind::Ellipse, 1) => has(MAJOR) && has(ANGLE),
            (Kind::Ellipse, _) => has(MINOR),
            (Kind::Keyhole, 1) => has(LENGTH) && has(ANGLE),
            (Kind::Keyhole, _) => has(RADIUS),
            _ => false,
        }
    }

    fn value_of(&self, key: &str, p: DVec2) -> FieldValue {
        let from = self.pts.first().copied().unwrap_or(p);
        let d = p - from;
        let across = || match self.pts.get(1).and_then(|&b| frame(from, b)) {
            Some((_, n)) => (p - from).dot(n).abs(),
            None => 0.0,
        };
        match key {
            H => FieldValue::Length(p.x),
            V => FieldValue::Length(p.y),
            ANGLE => FieldValue::Angle(d.y.atan2(d.x)),
            SWEEP => FieldValue::Angle(self.sweep_to(p)),
            WIDTH => FieldValue::Length(2.0 * d.x.abs()),
            HEIGHT if self.kind == Kind::CenteredRect => FieldValue::Length(2.0 * d.y.abs()),
            HEIGHT => FieldValue::Length(across()),
            RADIUS if self.kind == Kind::ElongatedHole => FieldValue::Length(across()),
            RADIUS if self.kind == Kind::Keyhole && self.stage() == 2 => {
                FieldValue::Length(self.pts.get(1).map_or(0.0, |c| c.distance(p)))
            }
            RADIUS if self.kind == Kind::CylindricalHole && self.stage() == 3 => {
                FieldValue::Length((d.length() - from.distance(self.pts[1])).abs())
            }
            MINOR => FieldValue::Length(
                self.pts
                    .get(1)
                    .and_then(|&m| ellipse_minor(from, m, p))
                    .unwrap_or(0.0),
            ),
            _ => FieldValue::Length(d.length()),
        }
    }

    /// The geometry for the points so far plus `p`: the shape itself once all
    /// points are there, guides before that. Empty when the points do not
    /// make one (in line, coinciding).
    fn made(&self, p: DVec2) -> Option<Made> {
        let mut pts = self.pts.clone();
        pts.push(p);
        let pts = &pts[..];
        let line = |a: DVec2, b: DVec2| (a != b).then_some(SketchEntity::Line { a, b });
        let done = pts.len() == self.kind.needed();
        // One point of several: nothing to show yet.
        if pts.len() == 1 && !done {
            return Some(Made::new(Vec::new()));
        }
        Some(match (self.kind, done) {
            (Kind::Point, _) => Made::new(vec![SketchEntity::Point { p }]),
            (Kind::Arc3, false) | (Kind::ArcLimits, false) | (Kind::Circle3, false)
                if pts.len() == 2 =>
            {
                Made::new(vec![line(pts[0], pts[1])?])
            }
            (Kind::Arc3, true) => Made::new(vec![arc_through_points(pts[0], pts[1], pts[2])?.0]),
            (Kind::ArcLimits, true) => {
                Made::new(vec![arc_through_points(pts[0], pts[2], pts[1])?.0])
            }
            (Kind::Circle3, true) => {
                let center = circumcenter(pts[0], pts[1], pts[2])?;
                Made::new(vec![SketchEntity::Circle {
                    center,
                    radius: center.distance(pts[0]),
                }])
            }
            (Kind::ArcCenter, false) => {
                let (c, s) = (pts[0], pts[1]);
                (c != s).then_some(())?;
                Made::new(vec![
                    line(c, s)?,
                    SketchEntity::Circle {
                        center: c,
                        radius: c.distance(s),
                    },
                ])
            }
            (Kind::ArcCenter, true) => {
                let (c, s, e) = (pts[0], pts[1], pts[2]);
                Made::new(vec![centre_arc(c, s, e, self.sweep_to(e))?])
            }
            (Kind::CenteredRect, _) => {
                let (c, q) = (pts[0], pts[1]);
                let a = 2.0 * c - q;
                if a.x == q.x || a.y == q.y {
                    return None;
                }
                let corners = [a, DVec2::new(q.x, a.y), q, DVec2::new(a.x, q.y)];
                Made::new(lines_through(&corners)).helper(SketchEntity::Point { p: c })
            }
            (
                Kind::OrientedRect | Kind::ElongatedHole | Kind::Ellipse | Kind::Parallelogram,
                false,
            ) => Made::new(vec![line(pts[0], pts[1])?]),
            (Kind::Parallelogram, true) => {
                let (a, b, c) = (pts[0], pts[1], pts[2]);
                let (_, n) = frame(a, b)?;
                if (c - b).dot(n).abs() <= 1.0e-9 * a.distance(b) {
                    return None;
                }
                Made::new(lines_through(&[a, b, c, a + (c - b)]))
            }
            (Kind::Ellipse, true) => {
                let (c, m) = (pts[0], pts[1]);
                Made::new(vec![SketchEntity::Ellipse {
                    center: c,
                    major: m - c,
                    minor: ellipse_minor(c, m, pts[2])?,
                    arc: None,
                }])
            }
            (Kind::OrientedRect, true) => {
                let (a, b) = (pts[0], pts[1]);
                let (_, n) = frame(a, b)?;
                let h = (pts[2] - a).dot(n);
                if h.abs() <= 1.0e-9 {
                    return None;
                }
                Made::new(lines_through(&[a, b, b + n * h, a + n * h]))
            }
            (Kind::ElongatedHole, true) => {
                let (c1, c2) = (pts[0], pts[1]);
                let (_, n) = frame(c1, c2)?;
                let r = (pts[2] - c1).dot(n).abs();
                if r <= 1.0e-9 {
                    return None;
                }
                let o = n * r;
                Made::new(vec![
                    SketchEntity::Line {
                        a: c1 - o,
                        b: c2 - o,
                    },
                    SketchEntity::Arc {
                        center: c2,
                        start: c2 - o,
                        end: c2 + o,
                    },
                    SketchEntity::Line {
                        a: c2 + o,
                        b: c1 + o,
                    },
                    SketchEntity::Arc {
                        center: c1,
                        start: c1 + o,
                        end: c1 - o,
                    },
                ])
                .helper(SketchEntity::Line { a: c1, b: c2 })
            }
            (Kind::CylindricalHole, false) if pts.len() == 2 => {
                let (c, s) = (pts[0], pts[1]);
                Made::new(vec![line(c, s)?]).helper(SketchEntity::Circle {
                    center: c,
                    radius: c.distance(s),
                })
            }
            (Kind::CylindricalHole, false) => {
                let (c, s, e) = (pts[0], pts[1], pts[2]);
                Made::new(vec![centre_arc(c, s, e, self.sweep_to(e))?])
            }
            (Kind::CylindricalHole, true) => {
                cylindrical_slot(pts[0], pts[1], pts[2], self.swept, pts[3]).ok()?
            }
            (Kind::Keyhole, false) if pts.len() == 2 => Made::new(vec![line(pts[0], pts[1])?]),
            (Kind::Keyhole, false) => {
                // The small end alone, as a circle.
                let r = pts[1].distance(pts[2]);
                (r > 1.0e-9).then_some(())?;
                Made::new(vec![SketchEntity::Circle {
                    center: pts[1],
                    radius: r,
                }])
                .helper(SketchEntity::Line {
                    a: pts[0],
                    b: pts[1],
                })
            }
            (Kind::Keyhole, true) => keyhole(
                pts[0],
                pts[1],
                pts[1].distance(pts[2]),
                pts[0].distance(pts[3]),
            )
            .ok()?,
            (Kind::Polygon, _) => {
                let (c, v) = (pts[0], pts[1]);
                if c == v {
                    return None;
                }
                let (corners, radius) = self.polygon_corners(c, v);
                let made = Made::new(lines_through(&corners));
                if self.constrain_shape {
                    made.helper(SketchEntity::Circle { center: c, radius })
                } else {
                    made
                }
            }
            _ => return None,
        })
    }

    fn track(&mut self, p: DVec2) {
        if self.sweeping() {
            let a = (p - self.pts[0]).to_angle();
            let mut delta = (a - self.last_dir).rem_euclid(TAU);
            if delta > PI {
                delta -= TAU;
            }
            // Only follow the turn while the cursor is off the centre.
            if p.distance(self.pts[0]) > 1.0e-9 {
                self.turned += delta;
                self.last_dir = a;
            }
        }
    }

    /// The point `p` (typed values applied) is final.
    fn commit(&mut self, cx: &mut Cx, p: DVec2, clicked: Option<Ref>) -> Flow {
        let typed = self.lock(H).is_some() && self.lock(V).is_some();
        let snap = clicked.or_else(|| point_at(cx, p, typed));
        // A point on a point already given defines nothing.
        if self.pts.iter().any(|q| q.distance(p) <= 1.0e-12) {
            return Flow::Continue;
        }
        if self.stage() + 1 < self.kind.needed() {
            if self.made(p).is_none() {
                return Flow::Continue;
            }
            if self.sweeping() {
                self.swept = self.sweep_to(p);
            }
            self.pts.push(p);
            self.snaps.push(snap);
            self.keep_typed();
            self.cursor = p;
            if self.sweeping() {
                self.turned = 0.0;
                self.last_dir = (p - self.pts[0]).to_angle();
            }
            return Flow::Continue;
        }
        let Some(made) = self.made(p) else {
            return Flow::Continue;
        };
        let Some(sketch_id) = cx.active_sketch else {
            return Flow::Finish;
        };
        self.pts.push(p);
        self.snaps.push(snap);
        self.keep_typed();
        let role = match cx.element_mode {
            ElementRole::Axis => ElementRole::Standard,
            role => role,
        };
        cx.doc.checkpoint();
        let mut sides = Vec::new();
        if let Some(s) = cx.doc.sketch_mut(sketch_id) {
            let ids: Vec<ElementId> = made
                .curves
                .iter()
                .map(|(curve, own)| {
                    let id = s.add(curve.clone());
                    s.set_role(id, own.unwrap_or(role));
                    id
                })
                .collect();
            let refs = self.constrain(s, &ids, &made);
            let mut joints = Vec::new();
            for (own, target) in refs.into_iter().zip(&self.snaps) {
                if let (Some(own), Some(target)) = (own, target) {
                    crate::auto_constraint::add(
                        s,
                        ConstraintKind::Coincident { a: own, b: *target },
                    );
                    joints.push((own, Some(*target)));
                }
            }
            if matches!(self.kind, Kind::Arc3 | Kind::ArcLimits | Kind::ArcCenter) {
                super::smooth_join::add(s, ids[0], &joints, cx.pick_tol);
            }
            if self.has_corners() && self.rounded > 0.0 {
                sides = ids[..4].to_vec();
            }
        }
        super::corner::Corner::round(cx, &sides, self.rounded);
        Flow::Finish
    }

    /// A typed angle of the first side (or an ellipse's major axis) that the
    /// shape still has becomes an angle dimension from the H axis.
    fn typed_angle(&self, s: &mut Sketch, angle: f64, of: Ref) {
        if let Some(t) = self.typed(ANGLE) {
            let turn = (angle - t).rem_euclid(TAU);
            if turn.min(TAU - turn) <= EPS {
                s.constrain(ConstraintKind::Angle {
                    a: Ref::H_AXIS,
                    b: of,
                    value: angle,
                });
            }
        }
    }

    /// Adds the constraints that keep the shape and the typed dimensions;
    /// returns, for every defining point, the reference that lies there (for
    /// coincidences with what the click snapped to).
    fn constrain(&self, s: &mut Sketch, ids: &[ElementId], made: &Made) -> Vec<Option<Ref>> {
        use ConstraintKind::*;
        let mut add = |s: &mut Sketch, kind: ConstraintKind| {
            let kind = on_current_branch(s, kind);
            s.constrain(kind);
        };
        let curve = |i: usize| Ref::curve(ids[i]);
        let start = |i: usize| Ref::start(ids[i]);
        let end = |i: usize| Ref::end(ids[i]);
        let close = |s: &mut Sketch, n: usize, add: &mut dyn FnMut(&mut Sketch, ConstraintKind)| {
            for i in 0..n {
                add(
                    s,
                    Coincident {
                        a: end(i),
                        b: start((i + 1) % n),
                    },
                );
            }
        };
        let p = &self.pts;
        let dims =
            |s: &mut Sketch, key: &str, actual: f64, kind: &dyn Fn(f64) -> ConstraintKind| {
                if let Some(v) = met(actual, self.typed(key)) {
                    s.constrain(kind(v));
                }
            };
        match self.kind {
            Kind::Point => vec![Some(start(0))],
            Kind::Arc3 | Kind::ArcLimits => {
                let reversed = matches!(made.curves[0].0, SketchEntity::Arc { start, .. }
                    if start.distance(p[0]) > 1.0e-12);
                let (first, last) = if reversed {
                    (end(0), start(0))
                } else {
                    (start(0), end(0))
                };
                if self.kind == Kind::Arc3 {
                    vec![Some(first), Some(curve(0)), Some(last)]
                } else {
                    vec![Some(first), Some(last), Some(curve(0))]
                }
            }
            Kind::ArcCenter => {
                let SketchEntity::Arc {
                    center, start: a, ..
                } = made.curves[0].0
                else {
                    return Vec::new();
                };
                dims(s, RADIUS, a.distance(center), &|value| Radius {
                    circle: curve(0),
                    value,
                });
                let forward = a.distance(p[1]) <= 1.0e-12;
                let (s_ref, e_ref) = if forward {
                    (start(0), end(0))
                } else {
                    (end(0), start(0))
                };
                vec![Some(Ref::center(ids[0])), Some(s_ref), Some(e_ref)]
            }
            Kind::Circle3 => vec![Some(curve(0)); 3],
            Kind::CenteredRect => {
                close(s, 4, &mut add);
                for i in 0..4 {
                    add(
                        s,
                        if i % 2 == 0 {
                            Horizontal { line: curve(i) }
                        } else {
                            Vertical { line: curve(i) }
                        },
                    );
                }
                // The centre is as far from each side as from the opposite
                // one, which ties a centred rectangle.
                for i in 0..2 {
                    add(
                        s,
                        Equidistant {
                            point: start(4),
                            a: curve(i),
                            b: curve(i + 2),
                            side: 1,
                        },
                    );
                }
                let d = p[1] - p[0];
                dims(s, WIDTH, 2.0 * d.x.abs(), &|value| Length {
                    line: curve(0),
                    value,
                });
                dims(s, HEIGHT, 2.0 * d.y.abs(), &|value| Length {
                    line: curve(1),
                    value,
                });
                vec![Some(start(4)), Some(start(2))]
            }
            Kind::OrientedRect => {
                close(s, 4, &mut add);
                add(
                    s,
                    Perpendicular {
                        a: curve(0),
                        b: curve(1),
                        ccw: true,
                    },
                );
                for (a, b) in [(0, 2), (1, 3)] {
                    add(
                        s,
                        Parallel {
                            a: curve(a),
                            b: curve(b),
                            reversed: true,
                        },
                    );
                }
                let side = p[0].distance(p[1]);
                dims(s, LENGTH, side, &|value| Length {
                    line: curve(0),
                    value,
                });
                self.typed_angle(s, (p[1] - p[0]).to_angle(), curve(0));
                let h = match made.curves[1].0 {
                    SketchEntity::Line { a, b } => a.distance(b),
                    _ => 0.0,
                };
                dims(s, HEIGHT, h, &|value| Length {
                    line: curve(1),
                    value,
                });
                vec![Some(start(0)), Some(start(1)), Some(curve(2))]
            }
            Kind::Parallelogram => {
                // Closed, opposite sides parallel; the first side's
                // typed length and angle become dimensions.
                close(s, 4, &mut add);
                for (a, b) in [(0, 2), (1, 3)] {
                    add(
                        s,
                        Parallel {
                            a: curve(a),
                            b: curve(b),
                            reversed: true,
                        },
                    );
                }
                dims(s, LENGTH, p[0].distance(p[1]), &|value| Length {
                    line: curve(0),
                    value,
                });
                self.typed_angle(s, (p[1] - p[0]).to_angle(), curve(0));
                vec![Some(start(0)), Some(start(1)), Some(start(2))]
            }
            Kind::ElongatedHole => {
                // Lines 0, 2, arcs 1, 3 in a closed chain, tangent at every
                // joint; the arcs' centres at the ends of the construction
                // axis (element 4), their radii equal.
                close(s, 4, &mut add);
                for i in 0..4 {
                    add(
                        s,
                        Tangent {
                            a: curve(i),
                            b: curve((i + 1) % 4),
                            side: 1,
                        },
                    );
                }
                add(
                    s,
                    Coincident {
                        a: Ref::center(ids[3]),
                        b: start(4),
                    },
                );
                add(
                    s,
                    Coincident {
                        a: Ref::center(ids[1]),
                        b: end(4),
                    },
                );
                add(
                    s,
                    Equal {
                        a: curve(1),
                        b: curve(3),
                    },
                );
                dims(s, LENGTH, p[0].distance(p[1]), &|value| Length {
                    line: curve(4),
                    value,
                });
                let r = match made.curves[1].0 {
                    SketchEntity::Arc { center, start, .. } => start.distance(center),
                    _ => 0.0,
                };
                dims(s, RADIUS, r, &|value| Radius {
                    circle: curve(1),
                    value,
                });
                vec![Some(start(4)), Some(end(4)), None]
            }
            Kind::CylindricalHole => {
                // Outer arc 0, end 1, inner arc 2, end 3 in a closed chain
                // (the inner arc runs against it), the ends tangent to both
                // arcs at every joint, their centres on the ends of the
                // construction centre line (element 4), the outer arc
                // concentric with it.
                for (a, b) in [
                    (end(0), start(1)),
                    (end(1), end(2)),
                    (start(2), start(3)),
                    (end(3), start(0)),
                ] {
                    add(s, Coincident { a, b });
                }
                for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
                    add(
                        s,
                        Tangent {
                            a: curve(a),
                            b: curve(b),
                            side: 1,
                        },
                    );
                }
                add(
                    s,
                    Concentric {
                        a: curve(0),
                        b: curve(4),
                    },
                );
                // The tangencies already put the inner arc's centre on the
                // bisector of the ends' centres, so a concentricity would
                // say one thing twice (around the closed chain the radii
                // add up: outer - end = inner + end = centre line) and the
                // sketch would show over-defined. Its centre lies instead
                // on the construction radius from the centre to the start
                // of the centre line (element 5), which crosses that
                // bisector at the centre.
                add(
                    s,
                    Coincident {
                        a: start(5),
                        b: Ref::center(ids[4]),
                    },
                );
                add(
                    s,
                    Coincident {
                        a: end(5),
                        b: start(4),
                    },
                );
                add(
                    s,
                    Coincident {
                        a: Ref::center(ids[2]),
                        b: curve(5),
                    },
                );
                add(
                    s,
                    Coincident {
                        a: Ref::center(ids[3]),
                        b: start(4),
                    },
                );
                add(
                    s,
                    Coincident {
                        a: Ref::center(ids[1]),
                        b: end(4),
                    },
                );
                if let Some(v) = met(p[0].distance(p[1]), self.typed_at(1, RADIUS)) {
                    s.constrain(Radius {
                        circle: curve(4),
                        value: v,
                    });
                }
                let r = match made.curves[3].0 {
                    SketchEntity::Arc { center, start, .. } => start.distance(center),
                    _ => 0.0,
                };
                if let Some(v) = met(r, self.typed_at(3, RADIUS)) {
                    s.constrain(Radius {
                        circle: curve(3),
                        value: v,
                    });
                }
                // The start click is where the centre line begins when it
                // was swept counter-clockwise, its end otherwise.
                let (first, last) = if self.swept > 0.0 {
                    (start(4), end(4))
                } else {
                    (end(4), start(4))
                };
                vec![Some(Ref::center(ids[4])), Some(first), Some(last), None]
            }
            Kind::Keyhole => {
                // Line 0, small arc 1, line 2, large arc 3 in a closed
                // chain; the lines tangent to the small arc and parallel to
                // the construction axis 4, whose ends hold the centres.
                close(s, 4, &mut add);
                for (a, b) in [(0, 1), (1, 2)] {
                    add(
                        s,
                        Tangent {
                            a: curve(a),
                            b: curve(b),
                            side: 1,
                        },
                    );
                }
                for i in [0, 2] {
                    add(
                        s,
                        Parallel {
                            a: curve(4),
                            b: curve(i),
                            reversed: false,
                        },
                    );
                }
                add(
                    s,
                    Coincident {
                        a: Ref::center(ids[3]),
                        b: start(4),
                    },
                );
                add(
                    s,
                    Coincident {
                        a: Ref::center(ids[1]),
                        b: end(4),
                    },
                );
                dims(s, LENGTH, p[0].distance(p[1]), &|value| Length {
                    line: curve(4),
                    value,
                });
                self.typed_angle(s, (p[1] - p[0]).to_angle(), curve(4));
                let radius = |i: usize| match made.curves[i].0 {
                    SketchEntity::Arc { center, start, .. } => start.distance(center),
                    _ => 0.0,
                };
                for (stage, arc) in [(2, 1), (3, 3)] {
                    if let Some(v) = met(radius(arc), self.typed_at(stage, RADIUS)) {
                        s.constrain(Radius {
                            circle: curve(arc),
                            value: v,
                        });
                    }
                }
                vec![Some(start(4)), Some(end(4)), None, None]
            }
            Kind::Ellipse => {
                // No constraint is added by itself: typed semi-axes
                // become dimensions.
                dims(s, MAJOR, p[0].distance(p[1]), &|value| SemiMajor {
                    ellipse: curve(0),
                    value,
                });
                self.typed_angle(s, (p[1] - p[0]).to_angle(), curve(0));
                if let SketchEntity::Ellipse { minor, .. } = made.curves[0].0 {
                    dims(s, MINOR, minor, &|value| SemiMinor {
                        ellipse: curve(0),
                        value,
                    });
                }
                vec![Some(Ref::center(ids[0])), None, Some(curve(0))]
            }
            Kind::Polygon => {
                let n = self.sides;
                close(s, n, &mut add);
                if !self.constrain_shape {
                    return vec![None, (!self.circumscribed).then(|| start(0))];
                }
                // Every corner on the construction circle, all sides equal:
                // centre, radius and turn stay free, as for the hexagon.
                for i in 0..n {
                    add(
                        s,
                        Coincident {
                            a: start(i),
                            b: curve(n),
                        },
                    );
                }
                for i in 1..n {
                    add(
                        s,
                        Equal {
                            a: curve(0),
                            b: curve(i),
                        },
                    );
                }
                // A typed radius is the distance of the second click: the
                // circle's radius for Inscribed. For Circumscribed it is the
                // apothem, the radius of the circle the polygon is drawn
                // around, so the dimension is the distance from the centre to
                // the first side and reads what was typed (before, it was the
                // corners' circle, 13.856 for a typed 12).
                if self.circumscribed {
                    if let Some(v) = met(p[0].distance(p[1]), self.typed(RADIUS)) {
                        let kind = crate::constrain::on_current_branch(
                            s,
                            Distance {
                                a: Ref::center(ids[n]),
                                b: curve(0),
                                value: v,
                                side: 1,
                            },
                        );
                        s.constrain(kind);
                    }
                } else {
                    dims(s, RADIUS, p[0].distance(p[1]), &|value| Radius {
                        circle: curve(n),
                        value,
                    });
                }
                if self.circumscribed {
                    // Side 0 runs from corner 0 to corner 1: the click is its
                    // middle. Only a point can be a middle: a click on a
                    // line or an axis places the side and is not constrained.
                    if let Some(Some(target)) = self
                        .snaps
                        .get(1)
                        .filter(|t| t.is_some_and(|t| !crate::auto_constraint::is_curve(s, &t)))
                    {
                        add(
                            s,
                            Midpoint {
                                point: *target,
                                line: curve(0),
                            },
                        );
                    }
                    vec![Some(Ref::center(ids[n])), None]
                } else {
                    vec![Some(Ref::center(ids[n])), Some(start(0))]
                }
            }
        }
    }
}

impl Command for Clicks {
    fn id(&self) -> &'static str {
        self.kind.id()
    }

    fn prompt(&self) -> &'static str {
        match (self.kind, self.stage()) {
            (Kind::Point, _) => "prompt_point",
            (Kind::Arc3, 0) => "prompt_arc3_start",
            (Kind::Arc3, 1) => "prompt_arc3_through",
            (Kind::Arc3, _) => "prompt_arc3_end",
            (Kind::ArcLimits, 0) => "prompt_arc3_start",
            (Kind::ArcLimits, 1) => "prompt_arc3_end",
            (Kind::ArcLimits, _) => "prompt_arc3_through",
            (Kind::ArcCenter, 0) => "prompt_arc_center",
            (Kind::ArcCenter, 1) => "prompt_arc_start",
            (Kind::ArcCenter, _) => "prompt_arc_end",
            (Kind::Circle3, 0) => "prompt_circle3_first",
            (Kind::Circle3, 1) => "prompt_circle3_second",
            (Kind::Circle3, _) => "prompt_circle3_third",
            (Kind::CenteredRect, 0) => "prompt_crect_center",
            (Kind::CenteredRect, _) => "prompt_crect_corner",
            (Kind::OrientedRect, 0) => "prompt_orect_first",
            (Kind::OrientedRect, 1) => "prompt_orect_second",
            (Kind::OrientedRect, _) => "prompt_orect_third",
            (Kind::Parallelogram, 0) => "prompt_orect_first",
            (Kind::Parallelogram, 1) => "prompt_orect_second",
            (Kind::Parallelogram, _) => "prompt_parallelogram_third",
            (Kind::ElongatedHole, 0) => "prompt_hole_first",
            (Kind::ElongatedHole, 1) => "prompt_hole_second",
            (Kind::ElongatedHole, _) => "prompt_hole_radius",
            (Kind::CylindricalHole, 0) => "prompt_arc_center",
            (Kind::CylindricalHole, 1) => "prompt_arc_start",
            (Kind::CylindricalHole, 2) => "prompt_arc_end",
            (Kind::CylindricalHole, _) => {
                // Says why the point under the cursor makes no slot.
                let p = &self.pts;
                match cylindrical_slot(p[0], p[1], p[2], self.swept, self.resolve(self.cursor)) {
                    Err(key) => key,
                    Ok(_) => "prompt_hole_radius",
                }
            }
            (Kind::Polygon, 0) => "prompt_polygon_center",
            (Kind::Polygon, _) => "prompt_polygon_corner",
            (Kind::Keyhole, 0) => "prompt_keyhole_large",
            (Kind::Keyhole, 1) => "prompt_keyhole_small",
            (Kind::Keyhole, 2) => "prompt_keyhole_small_radius",
            (Kind::Keyhole, _) => {
                let p = &self.pts;
                let q = self.resolve(self.cursor);
                match keyhole(p[0], p[1], p[1].distance(p[2]), p[0].distance(q)) {
                    Err(key) => key,
                    Ok(_) => "prompt_keyhole_large_radius",
                }
            }
            (Kind::Ellipse, 0) => "prompt_ellipse_center",
            (Kind::Ellipse, 1) => "prompt_ellipse_major",
            (Kind::Ellipse, _) => "prompt_ellipse_minor",
        }
    }

    fn request(&self) -> Request {
        Request {
            point: true,
            ..Default::default()
        }
    }

    fn settings(&self) -> ToolSettings {
        if self.has_corners() {
            return ToolSettings {
                rows: vec![super::corner::rounded_row(self.rounded)],
                more: Vec::new(),
            };
        }
        if self.kind != Kind::Polygon {
            return ToolSettings::default();
        }
        ToolSettings {
            rows: vec![
                Field {
                    key: SIDES,
                    value: FieldValue::Integer {
                        value: self.sides as i64,
                        min: MIN_SIDES as i64,
                        max: MAX_SIDES as i64,
                    },
                },
                Field {
                    key: BASE,
                    value: FieldValue::Choice {
                        options: &BASES,
                        selected: usize::from(self.circumscribed),
                    },
                },
            ],
            more: vec![Field {
                key: CONSTRAIN,
                value: FieldValue::Bool(self.constrain_shape),
            }],
        }
    }

    fn set_setting(&mut self, key: &str, value: FieldValue) -> bool {
        if let Some(r) = super::corner::rounded_value(&value) {
            if self.has_corners() && key == super::corner::ROUNDED {
                self.rounded = r;
                return true;
            }
        }
        if self.kind != Kind::Polygon {
            return false;
        }
        match (key, value) {
            (SIDES, FieldValue::Integer { value, .. }) => {
                self.sides = (value.max(0) as usize).clamp(MIN_SIDES, MAX_SIDES);
                true
            }
            (BASE, FieldValue::Choice { selected, .. }) if selected < BASES.len() => {
                // The clicks made so far stay: only what the second one means
                // changes.
                self.circumscribed = selected == 1;
                true
            }
            (CONSTRAIN, FieldValue::Bool(v)) => {
                self.constrain_shape = v;
                true
            }
            _ => false,
        }
    }

    fn remember(&self, memory: &mut ToolMemory) {
        if self.has_corners() {
            memory.rectangle_radius = self.rounded;
        }
        if self.kind == Kind::Polygon {
            memory.polygon_sides = self.sides;
            memory.polygon_circumscribed = self.circumscribed;
        }
    }

    fn first_point(&self) -> Option<Carried> {
        Some(Carried {
            role: self.first_role()?,
            p: *self.pts.first()?,
            snap: self.snaps.first().copied().flatten(),
        })
    }

    fn adopt_first(&mut self, carried: Carried) -> bool {
        if !self.pts.is_empty() || self.first_role() != Some(carried.role) {
            return false;
        }
        self.pts.push(carried.p);
        self.snaps.push(carried.snap);
        self.cursor = carried.p;
        true
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        self.track(p);
        self.cursor = p;
        let q = self.resolve(p);
        // The click's snap applies only where the point was not moved by a lock.
        let clicked = if q == p { cx.snapped } else { None };
        self.commit(cx, q, clicked)
    }

    fn hover(&mut self, p: DVec2) {
        self.track(p);
        self.cursor = p;
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        if self.pts.is_empty() {
            return Vec::new();
        }
        self.made(self.resolve(self.cursor))
            .map_or_else(Vec::new, |m| m.curves.into_iter().map(|c| c.0).collect())
    }

    fn live_fields(&self) -> Vec<LiveField> {
        let p = self.resolve(self.cursor);
        self.keys()
            .iter()
            .map(|&key| LiveField {
                key,
                value: self.value_of(key, p),
                locked: self.lock(key).is_some(),
            })
            .collect()
    }

    fn set_live(&mut self, cx: &mut Cx, key: &str, value: Option<FieldValue>) -> Flow {
        let Some(&key) = self.keys().iter().find(|k| **k == key) else {
            return Flow::Continue;
        };
        self.locks.retain(|l| l.0 != key);
        // A sweep is signed (its sign is the direction), so are coordinates
        // and angles; sizes are positive.
        if let Some(v) = typed_value(value, matches!(key, H | V | ANGLE | SWEEP)) {
            if key != SWEEP || (v != 0.0 && v.abs() < TAU) {
                self.locks.push((key, v));
            }
        }
        drop_contradicted(self, |t| &mut t.locks);
        if self.determined() && !cx.live_hold {
            let p = self.resolve(self.cursor);
            return self.commit(cx, p, None);
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_points_give_the_arc_through_them() {
        let (a, m, b) = (
            DVec2::new(5.0, 0.0),
            DVec2::new(0.0, 5.0),
            DVec2::new(-5.0, 0.0),
        );
        let (arc, reversed) = arc_through_points(a, m, b).unwrap();
        assert!(!reversed);
        let SketchEntity::Arc { center, .. } = arc else {
            unreachable!()
        };
        assert!(center.abs_diff_eq(DVec2::ZERO, 1e-12));
        // Through the bottom instead: the counter-clockwise arc runs from b.
        let (arc, reversed) = arc_through_points(a, DVec2::new(0.0, -5.0), b).unwrap();
        assert!(reversed);
        assert!(matches!(arc, SketchEntity::Arc { start, .. } if start == b));
        assert!(
            arc_through_points(a, DVec2::new(1.0, 0.0), b).is_none(),
            "in line"
        );
    }
}
