// SPDX-License-Identifier: AGPL-3.0-or-later
//! Annotations: leaders with breaks (ISO 128-22), balloons (ISO 6433),
//! centre marks and axis lines (ISO 128-24 chain lines) and the basic weld
//! symbols (ISO 2553).

use super::arrow::{arrow, ArrowKind};
use super::{circle, line, perp, polyline, unit, Style, TextBlock};
use glam::DVec2;
use kangal_exchange::export::sheet2d::text_width;
use kangal_kernel::draw2d::{Anchor, LineType, Stroke};

/// A leader: a line from `points[0]`, which carries the terminator, through
/// each break point to the last one.
pub fn leader(points: &[DVec2], end: ArrowKind, style: &Style) -> Vec<Stroke> {
    if points.len() < 2 {
        return Vec::new();
    }
    let mut out = vec![polyline(points.to_vec(), false, style.thin)];
    out.extend(arrow(points[0], points[1] - points[0], end, style));
    out
}

/// A leader ending in a horizontal shoulder with `block` written on it, on
/// the side the leader comes from (to the right when it ends right of its
/// tip).
pub fn leader_text(
    points: &[DVec2],
    block: &TextBlock,
    end: ArrowKind,
    style: &Style,
) -> Vec<Stroke> {
    let Some(last) = points.last().copied() else {
        return Vec::new();
    };
    let right = points.len() < 2 || last.x >= points[points.len() - 2].x;
    let w = block.width();
    let len = w + 2.0 * style.text_gap;
    let tip = last + DVec2::X * if right { len } else { -len };
    let mut pts = points.to_vec();
    pts.push(tip);
    let mut out = leader(&pts, end, style);
    let c = (last + tip) / 2.0 + DVec2::Y * style.text_offset;
    out.extend(block.place_bottom_center(c, 0.0, style.thin));
    out
}

/// The radius of a balloon holding `text` (at least 1.5 text heights, as
/// ISO 6433 draws them about twice the text height across, and wide enough
/// for the text).
pub fn balloon_radius(text: &str, style: &Style) -> f64 {
    let h = style.text_height;
    (1.5 * h).max(text_width(text, h) / 2.0 + h / 2.0)
}

/// The circle of a balloon at `at` with `text` centred in it.
pub fn numbered_circle(at: DVec2, text: &str, style: &Style) -> Vec<Stroke> {
    vec![
        circle(at, balloon_radius(text, style), style.thin),
        super::text(at, style.text_height, 0.0, Anchor::Center, text, style.thin),
    ]
}

/// A balloon: a circle at `at` with `text` centred in it and a leader from
/// the circle to `target`, ending in `end` (ISO 6433: a dot on a surface,
/// an arrow on an edge).
pub fn balloon(at: DVec2, text: &str, target: DVec2, end: ArrowKind, style: &Style) -> Vec<Stroke> {
    let r = balloon_radius(text, style);
    let mut out = numbered_circle(at, text, style);
    let d = target - at;
    if d.length() > r {
        let start = at + unit(d) * r;
        out.extend(leader(&[target, start], end, style));
    }
    out
}

/// A centre mark for the circle of `radius` about `center`: two chain lines
/// crossing at the centre, turned by `angle`, running `axis_overshoot` past
/// the circle. Small circles, whose lines would be too short for a chain
/// pattern, get continuous thin lines (ISO 128-24).
pub fn centre_mark(center: DVec2, radius: f64, angle: f64, style: &Style) -> Vec<Stroke> {
    let half = radius + style.axis_overshoot;
    let pen = if 2.0 * half < 12.0 {
        super::Pen {
            line: LineType::Continuous,
            ..style.chain
        }
    } else {
        style.chain
    };
    let u = DVec2::from_angle(angle);
    let v = perp(u);
    vec![
        line(center - u * half, center + u * half, pen),
        line(center - v * half, center + v * half, pen),
    ]
}

/// The axis between two edges `a` and `b` (each a start and an end point,
/// as for the two sides of a cylinder seen from the side): the chain line
/// halfway between them, run `axis_overshoot` past both ends.
pub fn axis_line(a: (DVec2, DVec2), b: (DVec2, DVec2), style: &Style) -> Vec<Stroke> {
    // Pair the ends so that the two edges run the same way.
    let b = if (b.1 - b.0).dot(a.1 - a.0) < 0.0 {
        (b.1, b.0)
    } else {
        b
    };
    let s = (a.0 + b.0) / 2.0;
    let e = (a.1 + b.1) / 2.0;
    let d = unit(e - s);
    vec![line(
        s - d * style.axis_overshoot,
        e + d * style.axis_overshoot,
        style.chain,
    )]
}

/// An axis line through two points (a hole pattern's centres, a symmetry
/// line), run `axis_overshoot` past both.
pub fn axis_through(a: DVec2, b: DVec2, style: &Style) -> Vec<Stroke> {
    let d = unit(b - a);
    vec![line(
        a - d * style.axis_overshoot,
        b + d * style.axis_overshoot,
        style.chain,
    )]
}

/// The frame drawn around a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FrameShape {
    #[default]
    None,
    Rectangle,
    /// A rectangle with half-round ends.
    Rounded,
    Circle,
    /// A flag: a rectangle whose right side is a point (Flag Note).
    Flag,
}

/// The frame of `shape` around the box `(lo, hi)`, `style.text_gap` off
/// it.
pub fn text_frame(shape: FrameShape, lo: DVec2, hi: DVec2, style: &Style) -> Vec<Stroke> {
    let g = style.text_gap;
    let (lo, hi) = (lo - DVec2::splat(g), hi + DVec2::splat(g));
    let pen = style.thin;
    let c = (lo + hi) / 2.0;
    let half = (hi - lo) / 2.0;
    match shape {
        FrameShape::None => Vec::new(),
        FrameShape::Rectangle => vec![polyline(
            vec![lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)],
            true,
            pen,
        )],
        FrameShape::Circle => vec![circle(c, half.length(), pen)],
        FrameShape::Rounded => {
            let r = half.y;
            let mut pts = Vec::new();
            for i in 0..=12 {
                let a = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * i as f64 / 12.0;
                pts.push(DVec2::new(hi.x, c.y) + DVec2::from_angle(a) * r);
            }
            for i in 0..=12 {
                let a = std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * i as f64 / 12.0;
                pts.push(DVec2::new(lo.x, c.y) + DVec2::from_angle(a) * r);
            }
            vec![polyline(pts, true, pen)]
        }
        FrameShape::Flag => vec![polyline(
            vec![
                lo,
                DVec2::new(hi.x, lo.y),
                DVec2::new(hi.x + half.y, c.y),
                hi,
                DVec2::new(lo.x, hi.y),
            ],
            true,
            pen,
        )],
    }
}

/// The basic weld symbols of ISO 2553 this library draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeldKind {
    Fillet,
    SquareButt,
    VButt,
    BevelButt,
    Spot,
}

/// Which side of the joint the weld is on (ISO 2553 system A: the arrow
/// side is drawn under the reference line, the other side above it, with a
/// dashed identification line).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WeldSide {
    #[default]
    Arrow,
    Other,
    Both,
}

/// The supplementary symbol of a weld's surface (ISO 2553 table 2): drawn
/// over the basic symbol, away from the reference line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WeldFinish {
    #[default]
    None,
    /// A straight line: the surface is flat (flush).
    Flush,
    /// An arc bulging away from the joint.
    Convex,
    /// An arc sagging towards the joint.
    Concave,
}

/// What a weld symbol carries besides its basic symbol (ISO 2553): the
/// supplementary symbol, the all-around circle and the field-weld flag at
/// the elbow, and the tail with its text (process, reference) at the far
/// end of the reference line.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WeldExtras {
    pub finish: WeldFinish,
    pub all_around: bool,
    pub field: bool,
    /// Text in the tail; empty: no tail.
    pub tail: String,
}

/// A weld symbol: an arrow from `joint` to `elbow`, a reference line from
/// `elbow` to the right, the basic symbol on the side asked for, the size
/// written left of the symbol and the length right of it.
pub fn weld(
    joint: DVec2,
    elbow: DVec2,
    kind: WeldKind,
    side: WeldSide,
    size: &str,
    length: &str,
    style: &Style,
) -> Vec<Stroke> {
    weld_with(
        joint,
        elbow,
        kind,
        side,
        size,
        length,
        &WeldExtras::default(),
        style,
    )
}

/// [`weld`] with its supplementary symbols (ISO 2553): the surface finish
/// over each basic symbol, the all-around circle and the field-weld flag
/// at the elbow, and the tail (a fork) with its text at the right end of
/// the reference line.
#[allow(clippy::too_many_arguments)]
pub fn weld_with(
    joint: DVec2,
    elbow: DVec2,
    kind: WeldKind,
    side: WeldSide,
    size: &str,
    length: &str,
    extras: &WeldExtras,
    style: &Style,
) -> Vec<Stroke> {
    let mut out = weld_basic(joint, elbow, kind, side, size, length, style);
    let h = style.text_height;
    let s = 1.5 * h;
    let ref_len = 6.0 * h;
    let mid = elbow + DVec2::X * (ref_len / 2.0);
    let pen = style.thin;
    // The finish, past the top of the basic symbol on each side drawn.
    if extras.finish != WeldFinish::None {
        let mut finish = |sign: f64| {
            let y = sign * (s + 0.6);
            let a = mid + DVec2::new(-s / 2.0, y);
            let b = mid + DVec2::new(s / 2.0, y);
            match extras.finish {
                WeldFinish::Flush => out.push(line(a, b, pen)),
                WeldFinish::Convex | WeldFinish::Concave => {
                    // A shallow arc through a and b, its middle 0.6 off.
                    let bulge = if extras.finish == WeldFinish::Convex {
                        sign
                    } else {
                        -sign
                    } * 0.6;
                    let pts = (0..=12)
                        .map(|i| {
                            let t = i as f64 / 12.0;
                            a.lerp(b, t) + DVec2::Y * (bulge * 4.0 * t * (1.0 - t))
                        })
                        .collect();
                    out.push(polyline(pts, false, pen));
                }
                WeldFinish::None => {}
            }
        };
        match side {
            WeldSide::Arrow => finish(-1.0),
            WeldSide::Other => finish(1.0),
            WeldSide::Both => {
                finish(-1.0);
                finish(1.0);
            }
        }
    }
    if extras.all_around {
        out.push(circle(elbow, 0.4 * h, pen));
    }
    if extras.field {
        // A flag on a staff up from the elbow, pointing to the tail.
        let top = elbow + DVec2::Y * (1.2 * h);
        out.push(line(elbow, top, pen));
        out.push(Stroke {
            prim: kangal_kernel::draw2d::Prim::Area {
                loops: vec![vec![
                    top,
                    top + DVec2::new(0.8 * h, -0.25 * h),
                    top + DVec2::new(0.0, -0.5 * h),
                ]],
                pattern: None,
            },
            pen,
        });
    }
    if !extras.tail.is_empty() {
        let end = elbow + DVec2::X * ref_len;
        let d = DVec2::new(0.6 * h, 0.6 * h);
        out.push(line(end, end + d, pen));
        out.push(line(end, end + DVec2::new(d.x, -d.y), pen));
        out.push(super::text(
            end + DVec2::new(d.x + style.text_gap, -h / 2.0),
            h,
            0.0,
            Anchor::BottomLeft,
            &extras.tail,
            pen,
        ));
    }
    out
}

/// The basic weld symbol of [`weld`].
fn weld_basic(
    joint: DVec2,
    elbow: DVec2,
    kind: WeldKind,
    side: WeldSide,
    size: &str,
    length: &str,
    style: &Style,
) -> Vec<Stroke> {
    let h = style.text_height;
    let s = 1.5 * h;
    let ref_len = 6.0 * h;
    let mut out = leader(&[joint, elbow], ArrowKind::Filled, style);
    out.push(line(elbow, elbow + DVec2::X * ref_len, style.thin));
    let mid = elbow + DVec2::X * (ref_len / 2.0);
    let draw_side = |sign: f64, out: &mut Vec<Stroke>| {
        let p = |x: f64, y: f64| mid + DVec2::new(x, y * sign);
        let pen = style.thin;
        match kind {
            WeldKind::Fillet => out.push(polyline(
                vec![p(-s / 2.0, 0.0), p(-s / 2.0, s), p(s / 2.0, 0.0)],
                false,
                pen,
            )),
            WeldKind::SquareButt => {
                out.push(line(p(-s / 4.0, 0.0), p(-s / 4.0, s), pen));
                out.push(line(p(s / 4.0, 0.0), p(s / 4.0, s), pen));
            }
            WeldKind::VButt => out.push(polyline(
                vec![p(-s / 2.0, s), p(0.0, 0.0), p(s / 2.0, s)],
                false,
                pen,
            )),
            WeldKind::BevelButt => out.push(polyline(
                vec![p(-s / 2.0, s), p(-s / 2.0, 0.0), p(s / 2.0, s)],
                false,
                pen,
            )),
            WeldKind::Spot => out.push(circle(p(0.0, 0.0), s / 2.0, pen)),
        }
        let base = |x: f64| p(x, if sign > 0.0 { 0.5 } else { -0.5 - h });
        if !size.is_empty() {
            out.push(super::text(
                base(-s / 2.0 - style.text_gap - text_width(size, h)),
                h,
                0.0,
                Anchor::BottomLeft,
                size,
                pen,
            ));
        }
        if !length.is_empty() {
            out.push(super::text(
                base(s / 2.0 + style.text_gap),
                h,
                0.0,
                Anchor::BottomLeft,
                length,
                pen,
            ));
        }
    };
    match side {
        WeldSide::Arrow => draw_side(-1.0, &mut out),
        WeldSide::Other => draw_side(1.0, &mut out),
        WeldSide::Both => {
            draw_side(-1.0, &mut out);
            draw_side(1.0, &mut out);
        }
    }
    // The identification line for a weld on one side only.
    if side != WeldSide::Both && kind != WeldKind::Spot {
        let y = if side == WeldSide::Arrow { 1.0 } else { -1.0 } * 0.8;
        out.push(line(
            elbow + DVec2::new(0.0, y),
            elbow + DVec2::new(ref_len, y),
            super::Pen {
                line: LineType::Dashed,
                ..style.thin
            },
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::draw2d::Prim;

    #[test]
    fn leader_with_breaks_and_shoulder() {
        let s = Style::default();
        let pts = [DVec2::ZERO, DVec2::new(10.0, 10.0), DVec2::new(20.0, 10.0)];
        let l = leader(&pts, ArrowKind::Filled, &s);
        let Prim::Polyline { points, .. } = &l[0].prim else {
            panic!()
        };
        assert_eq!(points.len(), 3);
        assert!(matches!(l[1].prim, Prim::Area { .. }));
        let lt = leader_text(&pts, &TextBlock::single("NOTE", 3.5), ArrowKind::Open, &s);
        let Prim::Polyline { points, .. } = &lt[0].prim else {
            panic!()
        };
        assert_eq!(points.len(), 4);
        assert!(points[3].x > 20.0);
        assert!(leader(&pts[..1], ArrowKind::Open, &s).is_empty());
    }

    #[test]
    fn balloon_circle_text_and_leader() {
        let s = Style::default();
        let b = balloon(
            DVec2::new(50.0, 50.0),
            "12",
            DVec2::ZERO,
            ArrowKind::Dot,
            &s,
        );
        assert!(matches!(b[0].prim, Prim::Circle { .. }));
        assert!(matches!(&b[1].prim, Prim::Text { text, .. } if text == "12"));
        assert!(b.len() > 2);
        assert!(balloon_radius("1", &s) >= 1.5 * s.text_height);
    }

    #[test]
    fn centre_marks_and_axes() {
        let s = Style::default();
        let big = centre_mark(DVec2::ZERO, 20.0, 0.0, &s);
        assert_eq!(big.len(), 2);
        assert_eq!(big[0].pen.line, LineType::Chain);
        let Prim::Line { a, b } = big[0].prim else {
            panic!()
        };
        assert!((a.x + 23.0).abs() < 1e-9 && (b.x - 23.0).abs() < 1e-9);
        let small = centre_mark(DVec2::ZERO, 2.0, 0.0, &s);
        assert_eq!(small[0].pen.line, LineType::Continuous);
        let ax = axis_line(
            (DVec2::new(0.0, 5.0), DVec2::new(40.0, 5.0)),
            (DVec2::new(40.0, -5.0), DVec2::new(0.0, -5.0)),
            &s,
        );
        let Prim::Line { a, b } = ax[0].prim else {
            panic!()
        };
        assert_eq!(a, DVec2::new(-3.0, 0.0));
        assert_eq!(b, DVec2::new(43.0, 0.0));
    }

    #[test]
    fn weld_supplementary_symbols_and_tail() {
        let s = Style::default();
        let plain = weld(
            DVec2::ZERO,
            DVec2::new(10.0, 10.0),
            WeldKind::VButt,
            WeldSide::Arrow,
            "",
            "",
            &s,
        );
        let extras = WeldExtras {
            finish: WeldFinish::Flush,
            all_around: true,
            field: true,
            tail: "111".into(),
        };
        let full = weld_with(
            DVec2::ZERO,
            DVec2::new(10.0, 10.0),
            WeldKind::VButt,
            WeldSide::Arrow,
            "",
            "",
            &extras,
            &s,
        );
        // Flush line, circle, flag staff and flag, two tail lines and text.
        assert_eq!(full.len(), plain.len() + 7);
        assert!(full
            .iter()
            .any(|st| matches!(&st.prim, Prim::Circle { center, .. } if *center == DVec2::new(10.0, 10.0))));
        assert!(full
            .iter()
            .any(|st| matches!(&st.prim, Prim::Text { text, .. } if text == "111")));
        // The flush line lies below the reference line (arrow side).
        let ref_len = 6.0 * s.text_height;
        assert!(full.iter().any(|st| matches!(st.prim, Prim::Line { a, b }
            if (a.y - b.y).abs() < 1e-12 && a.y < 10.0 - 1.5 * s.text_height
                && a.x > 10.0 && b.x < 10.0 + ref_len)));
    }

    #[test]
    fn text_frames_surround_the_box() {
        let s = Style::default();
        let lo = DVec2::new(0.0, 0.0);
        let hi = DVec2::new(20.0, 5.0);
        assert!(text_frame(FrameShape::None, lo, hi, &s).is_empty());
        for shape in [
            FrameShape::Rectangle,
            FrameShape::Rounded,
            FrameShape::Circle,
            FrameShape::Flag,
        ] {
            let f = text_frame(shape, lo, hi, &s);
            let (a, b) = crate::drawing_dim::bounds(&f).unwrap();
            assert!(
                a.x < lo.x && a.y < lo.y && b.x > hi.x && b.y > hi.y,
                "{shape:?}"
            );
        }
        // A flag points right, beyond the box.
        let f = text_frame(FrameShape::Flag, lo, hi, &s);
        let (_, b) = crate::drawing_dim::bounds(&f).unwrap();
        assert!(b.x > hi.x + 2.0);
    }

    #[test]
    fn weld_symbols_sit_on_their_side() {
        let s = Style::default();
        let w = weld(
            DVec2::ZERO,
            DVec2::new(10.0, 10.0),
            WeldKind::Fillet,
            WeldSide::Arrow,
            "a5",
            "100",
            &s,
        );
        let below = w.iter().any(|st| matches!(&st.prim, Prim::Polyline { points, .. } if points.len() == 3 && points.iter().all(|p| p.y <= 10.0 + 1e-9) && points.iter().any(|p| p.y < 9.0)));
        assert!(below);
        assert!(w.iter().any(|st| st.pen.line == LineType::Dashed));
        let both = weld(
            DVec2::ZERO,
            DVec2::new(10.0, 10.0),
            WeldKind::VButt,
            WeldSide::Both,
            "",
            "",
            &s,
        );
        assert!(!both.iter().any(|st| st.pen.line == LineType::Dashed));
    }
}
