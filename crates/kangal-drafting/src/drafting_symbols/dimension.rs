// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dimensions (ISO 129-1): linear, angular, radius, diameter and chamfer,
//! built from the measured points, the position of the dimension line and
//! the text, and the chained, cumulated (running) and stacked (parallel)
//! layouts.
//!
//! Text is aligned with its dimension line, above it, readable from the
//! bottom or the right of the sheet. Arrows turn outside when they do not
//! fit, and the text moves past the end of the line when it does not fit
//! between the extension lines.

use super::annotation::leader_text;
use super::arrow::{arrow, arrow_room, ArrowKind, ArrowPlacement};
use super::fold::Fold;
use super::tolerance::{prefix_with_sign, value_block, DimText};
use super::{line, perp, readable_angle, unit, Style, TextBlock};
use glam::DVec2;
use kangal_kernel::draw2d::{Prim, Stroke};
use std::f64::consts::{PI, TAU};

/// The choices every dimension shares.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Dim {
    pub text: DimText,
    pub arrow: ArrowKind,
    pub placement: ArrowPlacement,
    /// Moves the text along its line from where it would go, millimetres.
    pub text_shift: Option<f64>,
    /// The broken view it is drawn on: lengths are measured between the
    /// points as given and drawn between their places on paper. `at` is
    /// given on paper.
    pub fold: Fold,
    /// Drawn half, one arrow at this end and the line ending past the
    /// middle.
    pub half: Option<End>,
    /// The angle of the extension lines to the measuring direction, radians;
    /// `None`: square to it.
    pub slant: Option<f64>,
    /// The extension line of the first, the second point is not drawn.
    pub hidden: [bool; 2],
    /// The text stands beside, on a leader from the middle of the line.
    pub beside: bool,
    pub radius: RadiusForm,
}

/// How the line of a radius runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RadiusForm {
    /// From the centre when the text is inside the arc, else outside it.
    #[default]
    Auto,
    /// Always from the centre.
    Centre,
    /// Only the end with the arrow, inside the arc.
    Arrow,
    /// Bent twice: the centre is too far away to be shown.
    Kinked,
}

/// An end of a length: its first or its second point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    First,
    Second,
}

impl Dim {
    pub fn new(text: DimText) -> Dim {
        Dim {
            text,
            ..Dim::default()
        }
    }
}

/// Which way a linear dimension measures.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Orientation {
    /// Along the sheet's x.
    #[default]
    Horizontal,
    /// Along the sheet's y.
    Vertical,
    /// Along the line through the two points.
    Aligned,
    /// Along a given direction (an auxiliary view's axis).
    Along(DVec2),
}

impl Orientation {
    /// The measuring direction for points `p1` and `p2`.
    pub fn direction(self, p1: DVec2, p2: DVec2) -> DVec2 {
        match self {
            Orientation::Horizontal => DVec2::X,
            Orientation::Vertical => DVec2::Y,
            Orientation::Aligned => unit(p2 - p1),
            Orientation::Along(d) => unit(d),
        }
    }
}

/// An extension line from the feature point `p` to the dimension line at
/// `e`: it starts `extension_gap` off the feature and runs
/// `extension_overshoot` past the dimension line. None when the dimension
/// line passes within the gap of the point.
pub fn extension_line(p: DVec2, e: DVec2, style: &Style) -> Option<Stroke> {
    let v = e - p;
    let len = v.length();
    if len <= style.extension_gap {
        return None;
    }
    let d = v / len;
    Some(line(
        p + d * style.extension_gap,
        e + d * style.extension_overshoot,
        style.thin,
    ))
}

/// Where the extension line of point `p` meets the dimension line through
/// `at` along the unit direction `d`: straight across, or at the angle `slant`
/// to `d`.
pub fn foot(p: DVec2, at: DVec2, d: DVec2, slant: Option<f64>) -> DVec2 {
    let leaning = slant.map(|a| DVec2::from_angle(a).rotate(d));
    match leaning.filter(|s| s.perp_dot(d).abs() > 0.3) {
        Some(s) => p + s * ((at - p).perp_dot(d) / s.perp_dot(d)),
        None => {
            let n = perp(d);
            p + n * (at - p).dot(n)
        }
    }
}

/// How far above its line a text that stands beside begins, letter heights.
const BESIDE: f64 = 2.5;

/// A straight dimension line from `e1` to `e2` with arrows at the ends
/// `arrows` asks for and `block` written above it. `shift` is the default
/// text position along the line, from its middle, when the dimension does
/// not give one; None centres the text or moves it past `e2` when it does
/// not fit.
pub fn dimension_line(
    e1: DVec2,
    e2: DVec2,
    block: &TextBlock,
    arrows: [bool; 2],
    dim: &Dim,
    shift: Option<f64>,
    style: &Style,
) -> Vec<Stroke> {
    if dim.beside && !block.runs.is_empty() {
        let bare = Dim {
            beside: false,
            text_shift: Some(0.0),
            ..dim.clone()
        };
        let none = TextBlock::default();
        let mut out = dimension_line(e1, e2, &none, arrows, &bare, None, style);
        let d = unit(e2 - e1);
        let up = perp(DVec2::from_angle(readable_angle(d)));
        let mid = (e1 + e2) / 2.0;
        let along = d * dim.text_shift.unwrap_or(0.0) + DVec2::X * style.text_height;
        let corner = mid + up * (BESIDE * style.text_height) + along;
        out.extend(leader_text(&[mid, corner], block, ArrowKind::None, style));
        return out;
    }
    let mut out = Vec::new();
    let len = (e2 - e1).length();
    let d = unit(e2 - e1);
    let outside = dim.placement.outside(len, dim.arrow, style);
    let room = arrow_room(dim.arrow, style);
    let w = block.width();
    let ends = arrows.iter().filter(|a| **a).count() as f64;
    let inner = if outside { 0.0 } else { room * ends };
    let fits = w + 2.0 * style.text_gap + inner <= len;
    let along = dim
        .text_shift
        .or(shift)
        .map(|s| len / 2.0 + s)
        .unwrap_or(if fits {
            len / 2.0
        } else {
            let past = if outside && arrows[1] {
                room + style.text_gap
            } else {
                style.text_gap
            };
            len + past + style.text_gap + w / 2.0
        });

    // The line spans both ends, the outside arrows' tails and the text.
    let tail = |at_end: bool| {
        if outside && at_end {
            style.flipped_overrun.max(room * 2.0)
        } else {
            0.0
        }
    };
    let lo = (-tail(arrows[0])).min(along - w / 2.0 - style.text_gap);
    let hi = (len + tail(arrows[1])).max(along + w / 2.0 + style.text_gap);
    out.push(line(e1 + d * lo, e1 + d * hi, style.thin));

    let back = if outside { -1.0 } else { 1.0 };
    if arrows[0] {
        out.extend(arrow(e1, d * back, dim.arrow, style));
    }
    if arrows[1] {
        out.extend(arrow(e2, -d * back, dim.arrow, style));
    }

    let angle = readable_angle(d);
    let up = perp(DVec2::from_angle(angle));
    let c = e1 + d * along + up * style.text_offset;
    out.extend(block.place_bottom_center(c, angle, style.thin));
    out
}

/// A linear dimension between `p1` and `p2`, its line passing through `at`.
pub fn linear(
    p1: DVec2,
    p2: DVec2,
    at: DVec2,
    orientation: Orientation,
    dim: &Dim,
    style: &Style,
) -> Vec<Stroke> {
    let measured = (p2 - p1).dot(orientation.direction(p1, p2)).abs();
    // The middle of an outline may lie in a gap: its lines start beside it.
    let (p1, p2) = (dim.fold.beside(p1), dim.fold.beside(p2));
    let d = orientation.direction(p1, p2);
    let e1 = foot(p1, at, d, dim.slant);
    let e2 = foot(p2, at, d, dim.slant);
    let block = value_block(measured, false, &dim.text, style);
    let mut out = Vec::new();
    if let Some(end) = dim.half {
        let (p, from, to, hidden) = match end {
            End::First => (p1, e1, e2, dim.hidden[0]),
            End::Second => (p2, e2, e1, dim.hidden[1]),
        };
        out.extend(extension_line(p, from, style).filter(|_| !hidden));
        out.extend(half_line(from, to, &block, dim, style));
        return out;
    }
    out.extend(extension_line(p1, e1, style).filter(|_| !dim.hidden[0]));
    out.extend(extension_line(p2, e2, style).filter(|_| !dim.hidden[1]));
    out.extend(dimension_line(
        e1,
        e2,
        &block,
        [true, true],
        dim,
        None,
        style,
    ));
    out
}

/// The line of a half dimension: from its arrow at `from` past the middle
/// of the way to `to`, by a few arrow lengths (ISO 129-1).
fn half_line(from: DVec2, to: DVec2, block: &TextBlock, dim: &Dim, style: &Style) -> Vec<Stroke> {
    let half = from.distance(to) / 2.0;
    let past = (2.0 * style.arrow_length).min(half);
    let end = from + unit(to - from) * (half + past);
    dimension_line(from, end, block, [true, false], dim, None, style)
}

/// The counter-clockwise turn from angle `a` to angle `b`, in [0, 2π).
fn ccw(a: f64, b: f64) -> f64 {
    (b - a).rem_euclid(TAU)
}

/// The sector between the lines `vertex`-`p1` and `vertex`-`p2` that holds
/// `at`: (start angle, counter-clockwise sweep, whether the start ray lies
/// on the line through `p1`, and the signs of the start and end rays, -1
/// for a ray pointing away from its point). Each line counts both ways from
/// the vertex, so any of the four angles can be dimensioned.
pub fn angular_sector(
    vertex: DVec2,
    p1: DVec2,
    p2: DVec2,
    at: DVec2,
) -> (f64, f64, bool, [f64; 2]) {
    let a1 = (p1 - vertex).y.atan2((p1 - vertex).x);
    let a2 = (p2 - vertex).y.atan2((p2 - vertex).x);
    let t = (at - vertex).y.atan2((at - vertex).x);
    let mut best = (a1, ccw(a1, a2), true, [1.0, 1.0]);
    for s1 in [1.0, -1.0] {
        for s2 in [1.0, -1.0] {
            let r1 = if s1 > 0.0 { a1 } else { a1 + PI };
            let r2 = if s2 > 0.0 { a2 } else { a2 + PI };
            for (from, to, first, signs) in [(r1, r2, true, [s1, s2]), (r2, r1, false, [s2, s1])] {
                let sw = ccw(from, to);
                if sw <= PI + 1e-9 && ccw(from, t) <= sw {
                    best = (from, sw, first, signs);
                }
            }
        }
    }
    best
}

/// An angular dimension between the lines from `vertex` through `p1` and
/// through `p2`, its arc through `at`.
pub fn angular(
    vertex: DVec2,
    p1: DVec2,
    p2: DVec2,
    at: DVec2,
    dim: &Dim,
    style: &Style,
) -> Vec<Stroke> {
    let (start, sw, starts_on_p1, signs) = angular_sector(vertex, p1, p2, at);
    let (q_start, q_end) = if starts_on_p1 { (p1, p2) } else { (p2, p1) };
    let (s_start, s_end) = (signs[0], signs[1]);
    let r = (at - vertex).length().max(1e-6);
    // Extension lines along the rays, where the arc lies beyond the feature.
    let from = |q: DVec2, s: f64| {
        let from = if s > 0.0 {
            (q - vertex).length() + style.extension_gap
        } else {
            0.0
        };
        (r > from).then_some(from)
    };
    let ends = [from(q_start, s_start), from(q_end, s_end)];
    let block = value_block(sw.to_degrees(), true, &dim.text, style);
    arc_line(vertex, [start, sw], r, ends, &block, dim, style)
}

/// A dimension line that is an arc about `center` of radius `r`, from the
/// angle `start` over `sweep`, with arrows, `block` over its middle, and at
/// each end an extension line from the distance `ends` gives, if any.
pub(super) fn arc_line(
    center: DVec2,
    [start, sweep]: [f64; 2],
    r: f64,
    ends: [Option<f64>; 2],
    block: &TextBlock,
    dim: &Dim,
    style: &Style,
) -> Vec<Stroke> {
    let end = start + sweep;
    let dir = |a: f64| DVec2::from_angle(a);
    let mut out = Vec::new();
    for (a, from) in [(start, ends[0]), (end, ends[1])] {
        let Some(from) = from else {
            continue;
        };
        let past = if r > from { 1.0 } else { -1.0 } * style.extension_overshoot;
        out.push(line(
            center + dir(a) * from,
            center + dir(a) * (r + past),
            style.thin,
        ));
    }
    let outside = dim.placement.outside(r * sweep, dim.arrow, style);
    let over = if outside {
        style
            .flipped_overrun
            .max(2.0 * arrow_room(dim.arrow, style))
            / r
    } else {
        0.0
    };
    out.push(Stroke {
        prim: Prim::Arc {
            center,
            radius: r,
            start: start - over,
            end: end + over,
        },
        pen: style.thin,
    });
    let back = if outside { -1.0 } else { 1.0 };
    for (a, turn) in [(start, 1.0), (end, -1.0)] {
        let along = perp(dir(a)) * turn * back;
        out.extend(arrow(center + dir(a) * r, along, dim.arrow, style));
    }
    let mid = start + sweep / 2.0 + dim.text_shift.unwrap_or(0.0) / r;
    let angle = readable_angle(perp(dir(mid)));
    let up = perp(DVec2::from_angle(angle));
    out.extend(block.place_bottom_center(
        center + dir(mid) * r + up * style.text_offset,
        angle,
        style.thin,
    ));
    out
}

/// A radius dimension of the arc of `radius` about `center`, its line
/// pointing at `at`. Inside the arc the line runs from the centre with the
/// arrow on the arc; outside it starts at the arc with the arrow pointing
/// in, and carries the text past `at` if needed.
pub fn radius(center: DVec2, radius: f64, at: DVec2, dim: &Dim, style: &Style) -> Vec<Stroke> {
    let mut text = dim.text.clone();
    text.prefix = prefix_with_sign(&text.prefix, "R");
    let block = value_block(radius, false, &text, style);
    let d = unit(at - center);
    let p = center + d * radius;
    let reach = (at - center).dot(d);
    let w = block.width();
    let room = arrow_room(dim.arrow, style) + 2.0 * style.text_gap;
    match dim.radius {
        RadiusForm::Auto => {}
        RadiusForm::Centre => {
            let past = || reach - radius / 2.0 + w / 2.0 + style.text_gap;
            let shift = (reach > radius).then(past);
            return dimension_line(center, p, &block, [false, true], dim, shift, style);
        }
        RadiusForm::Arrow => {
            let from = p - d * (2.0 * room + w);
            return dimension_line(from, p, &block, [false, true], dim, None, style);
        }
        RadiusForm::Kinked => {
            let points = kinked(p, d, w + 2.0 * room, style);
            let ends = [false, true];
            let mut out = dimension_line(points[1], p, &block, ends, dim, None, style);
            out.push(line(points[1], points[2], style.thin));
            out.push(line(points[2], points[3], style.thin));
            return out;
        }
    }
    if (at - center).length() <= radius {
        dimension_line(center, p, &block, [false, true], dim, None, style)
    } else {
        let mut out = Vec::new();
        let room = arrow_room(dim.arrow, style);
        let w = block.width();
        let reach = ((at - center).length() - radius).max(room + 2.0 * style.text_gap + w);
        let q = p + d * reach;
        out.push(line(p, q, style.thin));
        out.extend(arrow(p, d, dim.arrow, style));
        let angle = readable_angle(d);
        let up = perp(DVec2::from_angle(angle));
        let along = dim.text_shift.unwrap_or(0.0);
        let c = q - d * (style.text_gap + w / 2.0) + d * along + up * style.text_offset;
        out.extend(block.place_bottom_center(c, angle, style.thin));
        out
    }
}

/// The corners of a kinked radius line that ends at `p` of the arc, `d` the
/// direction from the centre: 25 mm of paper back, 12 aside and 25 back; the
/// first stretch at least `least` long.
fn kinked(p: DVec2, d: DVec2, least: f64, style: &Style) -> [DVec2; 4] {
    let mm = style.paper;
    let a = p - d * (25.0 * mm).max(least);
    let b = a + perp(d) * (12.0 * mm);
    [p, a, b, b - d * (25.0 * mm)]
}

/// A diameter dimension of the circle of `radius` about `center`, its line
/// through the centre towards `at`. With `at` outside the circle the text
/// goes there, on the line carried past the circle.
pub fn diameter(center: DVec2, radius: f64, at: DVec2, dim: &Dim, style: &Style) -> Vec<Stroke> {
    let mut text = dim.text.clone();
    text.prefix = prefix_with_sign(&text.prefix, "Ø");
    let block = value_block(2.0 * radius, false, &text, style);
    let d = unit(at - center);
    let e1 = center - d * radius;
    let e2 = center + d * radius;
    // Its first end is the one on the side of `at`.
    if let Some(end) = dim.half {
        let (from, to) = match end {
            End::First => (e2, e1),
            End::Second => (e1, e2),
        };
        return half_line(from, to, &block, dim, style);
    }
    let reach = (at - center).dot(d);
    let shift = (reach > radius).then(|| reach + block.width() / 2.0 + style.text_gap);
    dimension_line(e1, e2, &block, [true, true], dim, shift, style)
}

/// How a chamfer is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ChamferForm {
    /// "2 × 45°".
    #[default]
    LengthAngle,
    /// "2 × 3".
    LengthLength,
    /// "2".
    Length,
    /// "45°".
    Angle,
}

/// The chamfer's values for the edge `a`-`b` measured against `reference`
/// (the direction of the edge the length is taken along): the length along
/// the reference, the length across it, and the angle in degrees.
pub fn chamfer_values(a: DVec2, b: DVec2, reference: DVec2) -> (f64, f64, f64) {
    let r = unit(reference);
    let v = b - a;
    let along = v.dot(r).abs();
    let across = v.dot(perp(r)).abs();
    let angle = across.atan2(along).to_degrees();
    (along, across, angle)
}

/// A chamfer dimension: a leader from the middle of the chamfer edge
/// `a`-`b` to `at`, then a shoulder carrying the text.
pub fn chamfer(
    a: DVec2,
    b: DVec2,
    reference: DVec2,
    at: DVec2,
    form: ChamferForm,
    dim: &Dim,
    style: &Style,
) -> Vec<Stroke> {
    let (along, across, angle) = chamfer_values(a, b, reference);
    let mut own = *style;
    own.keep_zeros |= dim.text.look.keep_zeros;
    if let Some(d) = dim.text.look.decimals {
        own.precision = 10f64.powi(-i32::from(d.min(8)));
        own.angle_precision = own.precision;
    }
    let style = &own;
    let l = style.length(along);
    let value = match form {
        ChamferForm::LengthAngle => {
            format!("{l} × {}°", style.number(angle, style.angle_precision))
        }
        ChamferForm::LengthLength => format!("{l} × {}", style.length(across)),
        ChamferForm::Length => l,
        ChamferForm::Angle => format!("{}°", style.number(angle, style.angle_precision)),
    };
    let mut text = dim.text.clone();
    if text.value.is_none() {
        text.value = Some(value);
    }
    let block = value_block(along, false, &text, style);
    let tip = (a + b) / 2.0;
    let kind = if dim.arrow == ArrowKind::Oblique {
        ArrowKind::Open
    } else {
        dim.arrow
    };
    leader_text(&[tip, at], &block, kind, style)
}

/// Removes repeated strokes (shared extension lines of chained and stacked
/// dimensions).
fn dedup(strokes: Vec<Stroke>) -> Vec<Stroke> {
    let mut out: Vec<Stroke> = Vec::with_capacity(strokes.len());
    for s in strokes {
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// Chained dimensions: one linear dimension between each pair of
/// neighbouring points, all on the line through `at`.
pub fn chained(
    points: &[DVec2],
    at: DVec2,
    orientation: Orientation,
    dim: &Dim,
    style: &Style,
) -> Vec<Stroke> {
    let o = match orientation {
        Orientation::Aligned if points.len() >= 2 => {
            Orientation::Along(points[points.len() - 1] - points[0])
        }
        o => o,
    };
    dedup(
        points
            .windows(2)
            .flat_map(|w| linear(w[0], w[1], at, o, dim, style))
            .collect(),
    )
}

/// Stacked (parallel) dimensions from `base` to each point, the first on
/// the line through `first_at`, the next ones `spacing` further out, the
/// nearest point first.
pub fn stacked(
    base: DVec2,
    points: &[DVec2],
    first_at: DVec2,
    spacing: f64,
    orientation: Orientation,
    dim: &Dim,
    style: &Style,
) -> Vec<Stroke> {
    let Some(last) = points.last() else {
        return Vec::new();
    };
    let o = match orientation {
        Orientation::Aligned => Orientation::Along(*last - base),
        o => o,
    };
    let d = o.direction(base, *last);
    let n = perp(d);
    let side = if (first_at - dim.fold.to_paper(base)).dot(n) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let mut sorted: Vec<DVec2> = points.to_vec();
    sorted.sort_by(|a, b| {
        (*a - base)
            .dot(d)
            .abs()
            .total_cmp(&(*b - base).dot(d).abs())
    });
    dedup(
        sorted
            .iter()
            .enumerate()
            .flat_map(|(i, p)| {
                linear(
                    base,
                    *p,
                    first_at + n * side * spacing * i as f64,
                    o,
                    dim,
                    style,
                )
            })
            .collect(),
    )
}

/// Cumulated (running) dimensions from `origin`: one dimension line through
/// `at` starting at a small circle on the origin, an arrow at each point,
/// each value written along its extension line, "0" at the origin.
pub fn cumulated(
    origin: DVec2,
    points: &[DVec2],
    at: DVec2,
    orientation: Orientation,
    dim: &Dim,
    style: &Style,
) -> Vec<Stroke> {
    let Some(last) = points.last() else {
        return Vec::new();
    };
    let o = match orientation {
        Orientation::Aligned => Orientation::Along(*last - origin),
        o => o,
    };
    let d = o.direction(origin, *last);
    let n = perp(d);
    let paper = |p: DVec2| dim.fold.to_paper(p);
    let foot = |p: DVec2| paper(p) + n * (at - paper(p)).dot(n);
    let e0 = foot(origin);
    let mut out = Vec::new();
    let (mut lo, mut hi) = (0.0f64, 0.0f64);
    let mut ticks = vec![(paper(origin), e0, 0.0)];
    for p in points {
        let e = foot(*p);
        let on_paper = (e - e0).dot(d);
        lo = lo.min(on_paper);
        hi = hi.max(on_paper);
        ticks.push((paper(*p), e, (*p - origin).dot(d)));
    }
    out.push(line(e0 + d * lo, e0 + d * hi, style.thin));
    out.push(super::circle(e0, style.dot_diameter, style.thin));
    for (i, (p, e, s)) in ticks.iter().enumerate() {
        out.extend(extension_line(*p, *e, style));
        if i > 0 && s.abs() > 1e-9 {
            out.extend(arrow(*e, -d * s.signum(), dim.arrow, style));
        }
        // The value along the extension line, past the dimension line.
        let mut text = dim.text.clone();
        if i == 0 {
            text.value = Some("0".into());
            text.tolerance = Default::default();
        }
        let block = value_block(s.abs(), false, &text, style);
        let out_dir = {
            let v = *e - *p;
            if v.length() > 1e-9 {
                v.normalize()
            } else {
                n
            }
        };
        let angle = readable_angle(out_dir);
        let t = DVec2::from_angle(angle);
        let up = perp(t);
        let w = block.width();
        let c = *e + out_dir * (style.extension_overshoot + style.text_gap + w / 2.0);
        // Bottom-centre on the side of the extension line the text's "up" faces.
        let c = c + up * style.text_offset;
        out.extend(block.place_bottom_center(c, angle, style.thin));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drafting_symbols::tolerance::Tolerance;

    fn texts(s: &[Stroke]) -> Vec<String> {
        s.iter()
            .filter_map(|s| match &s.prim {
                Prim::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn lines(s: &[Stroke]) -> Vec<(DVec2, DVec2)> {
        s.iter()
            .filter_map(|s| match &s.prim {
                Prim::Line { a, b } => Some((*a, *b)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn horizontal_linear_measures_along_x() {
        let s = Style::default();
        let out = linear(
            DVec2::new(0.0, 0.0),
            DVec2::new(40.0, 10.0),
            DVec2::new(20.0, 30.0),
            Orientation::Horizontal,
            &Dim::default(),
            &s,
        );
        assert_eq!(texts(&out), ["40"]);
        // Extension lines start 2 mm off the points and end 2 mm past y = 30.
        let l = lines(&out);
        assert!(l
            .iter()
            .any(|(a, b)| *a == DVec2::new(0.0, 2.0) && *b == DVec2::new(0.0, 32.0)));
        assert!(l
            .iter()
            .any(|(a, b)| *a == DVec2::new(40.0, 12.0) && *b == DVec2::new(40.0, 32.0)));
        // The dimension line itself.
        assert!(l
            .iter()
            .any(|(a, b)| a.y == 30.0 && b.y == 30.0 && a.x == 0.0 && b.x == 40.0));
    }

    #[test]
    fn vertical_and_aligned() {
        let s = Style::default();
        let v = linear(
            DVec2::ZERO,
            DVec2::new(10.0, 25.0),
            DVec2::new(-15.0, 0.0),
            Orientation::Vertical,
            &Dim::default(),
            &s,
        );
        assert_eq!(texts(&v), ["25"]);
        let a = linear(
            DVec2::ZERO,
            DVec2::new(30.0, 40.0),
            DVec2::new(-10.0, 10.0),
            Orientation::Aligned,
            &Dim::default(),
            &s,
        );
        assert_eq!(texts(&a), ["50"]);
        // Aligned text turns with the line.
        let Some(Prim::Text { angle, .. }) = a
            .iter()
            .map(|s| &s.prim)
            .find(|p| matches!(p, Prim::Text { .. }))
        else {
            panic!()
        };
        assert!((angle - (40f64).atan2(30.0)).abs() < 1e-9);
    }

    #[test]
    fn short_dimensions_flip_arrows_and_move_the_text() {
        let s = Style::default();
        let out = linear(
            DVec2::ZERO,
            DVec2::new(3.0, 0.0),
            DVec2::new(0.0, 10.0),
            Orientation::Horizontal,
            &Dim::default(),
            &s,
        );
        let l = lines(&out);
        // The dimension line runs past both ends.
        let dl = l.iter().find(|(a, b)| a.y == 10.0 && b.y == 10.0).unwrap();
        assert!(dl.0.x < 0.0 && dl.1.x > 3.0);
        // The text sits past the second point.
        let Some(Prim::Text { at, .. }) = out
            .iter()
            .map(|s| &s.prim)
            .find(|p| matches!(p, Prim::Text { .. }))
        else {
            panic!()
        };
        assert!(at.x > 3.0);
    }

    /// R500 about (0, -500), its arrow at 80 degrees.
    #[test]
    fn a_far_centre_gets_a_line_with_a_kink() {
        let center = DVec2::new(0.0, -500.0);
        let d = DVec2::from_angle(80f64.to_radians());
        let s = Style::default();
        let got = kinked(center + d * 500.0, d, 0.0, &s);
        for (p, (x, y)) in got.into_iter().zip([
            (86.824, -7.596),
            (82.483, -32.216),
            (70.665, -30.133),
            (66.324, -54.753),
        ]) {
            assert!((p - DVec2::new(x, y)).length() < 2e-3, "{got:?}");
        }
        let dim = Dim {
            radius: RadiusForm::Kinked,
            ..Dim::default()
        };
        let out = radius(center, 500.0, DVec2::new(80.0, -60.0), &dim, &s);
        assert_eq!(texts(&out), ["R500"]);
    }

    /// Lines leaning at 60 degrees leave the value as it is; one of them is
    /// left out, and the text goes on a shelf beside.
    #[test]
    fn slanted_and_hidden_extension_lines_measure_the_same() {
        let s = Style::default();
        let dim = Dim {
            slant: Some(60f64.to_radians()),
            hidden: [true, false],
            beside: true,
            ..Dim::default()
        };
        let (a, b) = (DVec2::ZERO, DVec2::new(40.0, 0.0));
        let at = DVec2::new(20.0, 10.0);
        let out = linear(a, b, at, Orientation::Horizontal, &dim, &s);
        assert_eq!(texts(&out), ["40"]);
        let e = foot(b, at, DVec2::X, dim.slant);
        let shift = 10.0 / 60f64.to_radians().tan();
        assert!(e.distance(DVec2::new(40.0 + shift, 10.0)) < 1e-9);
        let from = |p: DVec2| {
            let near = |q: &DVec2| (q.distance(p) - s.extension_gap).abs() < 1e-9;
            lines(&out).iter().any(|(q, _)| near(q))
        };
        assert!(from(b) && !from(a));
        assert_eq!(foot(b, at, DVec2::X, None), DVec2::new(40.0, 10.0));
    }

    #[test]
    fn angular_picks_the_sector_holding_the_position() {
        let s = Style::default();
        let v = DVec2::ZERO;
        let out = angular(
            v,
            DVec2::new(10.0, 0.0),
            DVec2::new(0.0, 10.0),
            DVec2::new(20.0, 20.0),
            &Dim::default(),
            &s,
        );
        assert_eq!(texts(&out), ["90°"]);
        // The supplementary sector across the vertex line.
        let out = angular(
            v,
            DVec2::new(10.0, 0.0),
            DVec2::new(10.0, 10.0),
            DVec2::new(-5.0, 20.0),
            &Dim::default(),
            &s,
        );
        assert_eq!(texts(&out), ["135°"]);
        let (_, sw, _, _) = angular_sector(
            v,
            DVec2::new(10.0, 0.0),
            DVec2::new(10.0, 10.0),
            DVec2::new(20.0, 5.0),
        );
        assert!((sw.to_degrees() - 45.0).abs() < 1e-9);
    }

    #[test]
    fn radius_and_diameter_prefixes() {
        let s = Style::default();
        let r = radius(
            DVec2::ZERO,
            20.0,
            DVec2::new(10.0, 10.0),
            &Dim::default(),
            &s,
        );
        assert_eq!(texts(&r), ["R20"]);
        let r = radius(DVec2::ZERO, 5.0, DVec2::new(30.0, 0.0), &Dim::default(), &s);
        assert_eq!(texts(&r), ["R5"]);
        let d = diameter(DVec2::ZERO, 12.5, DVec2::new(0.0, 5.0), &Dim::default(), &s);
        assert_eq!(texts(&d), ["Ø25"]);
        // Six alike: the count goes before the sign, not in its place.
        let mut six = Dim::default();
        six.text.prefix = "6x ".into();
        let d = diameter(DVec2::ZERO, 5.5, DVec2::new(40.0, 0.0), &six, &s);
        assert_eq!(texts(&d), ["6x Ø11"]);
        let r = radius(DVec2::ZERO, 5.0, DVec2::new(30.0, 0.0), &six, &s);
        assert_eq!(texts(&r), ["6x R5"]);
        let t = Dim::new(DimText::with_tolerance(Tolerance::Class {
            class: "H7".into(),
            values: false,
        }));
        let d = diameter(DVec2::ZERO, 12.5, DVec2::new(40.0, 0.0), &t, &s);
        assert_eq!(texts(&d), ["Ø25", "H7"]);
    }

    #[test]
    fn chamfer_forms() {
        let s = Style::default();
        let (along, across, angle) =
            chamfer_values(DVec2::new(0.0, 2.0), DVec2::new(2.0, 0.0), DVec2::X);
        assert!(
            (along - 2.0).abs() < 1e-9
                && (across - 2.0).abs() < 1e-9
                && (angle - 45.0).abs() < 1e-9
        );
        let out = chamfer(
            DVec2::new(0.0, 2.0),
            DVec2::new(2.0, 0.0),
            DVec2::X,
            DVec2::new(15.0, 15.0),
            ChamferForm::LengthAngle,
            &Dim::default(),
            &s,
        );
        assert_eq!(texts(&out), ["2 × 45°"]);
        let out = chamfer(
            DVec2::new(0.0, 3.0),
            DVec2::new(2.0, 0.0),
            DVec2::X,
            DVec2::new(15.0, 15.0),
            ChamferForm::LengthLength,
            &Dim::default(),
            &s,
        );
        assert_eq!(texts(&out), ["2 × 3"]);
    }

    #[test]
    fn layouts() {
        let s = Style::default();
        let pts = [DVec2::ZERO, DVec2::new(10.0, 0.0), DVec2::new(30.0, 0.0)];
        let c = chained(
            &pts,
            DVec2::new(0.0, 15.0),
            Orientation::Horizontal,
            &Dim::default(),
            &s,
        );
        assert_eq!(texts(&c), ["10", "20"]);
        // The shared extension line at x = 10 is drawn once.
        let at10 = lines(&c)
            .iter()
            .filter(|(a, b)| a.x == 10.0 && b.x == 10.0 && b.y > a.y)
            .count();
        assert_eq!(at10, 1);
        let st = stacked(
            DVec2::ZERO,
            &pts[1..],
            DVec2::new(0.0, 10.0),
            7.0,
            Orientation::Horizontal,
            &Dim::default(),
            &s,
        );
        assert_eq!(texts(&st), ["10", "30"]);
        assert!(lines(&st).iter().any(|(a, b)| a.y == 17.0 && b.y == 17.0));
        let cu = cumulated(
            DVec2::ZERO,
            &pts[1..],
            DVec2::new(0.0, 10.0),
            Orientation::Horizontal,
            &Dim::default(),
            &s,
        );
        assert_eq!(texts(&cu), ["0", "10", "30"]);
        assert!(cu.iter().any(|s| matches!(s.prim, Prim::Circle { .. })));
    }
}
