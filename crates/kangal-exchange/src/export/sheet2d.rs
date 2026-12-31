// SPDX-License-Identifier: AGPL-3.0-or-later
//! Geometry the sheet writers (PDF, DXF) and the app's sheet canvas share
//! (docs/design/drafting.md §5): ISO 128 dash patterns, arc sweeps and points,
//! hatch lines clipped to an area, text metrics and anchors, and the distance
//! from a point to a primitive (hover and picking).
//!
//! Everything is in sheet millimetres, y up, as `draw2d` has it.

use glam::DVec2;
use kangal_kernel::draw2d::{Anchor, LineType, Pen, Prim, Sheet, Stroke};
use std::f64::consts::TAU;

/// The cap height of Helvetica as a fraction of its em (font size): a text
/// `height` in `draw2d` is the height of its capitals, so the font size is
/// `height / CAP_HEIGHT`.
pub const CAP_HEIGHT: f64 = 0.718;

/// Most hatch lines one area may get; a finer pattern is drawn coarser.
pub const MAX_HATCH_LINES: usize = 20_000;

/// The dash pattern of a line type: lengths in millimetres, dash, gap, dash,
/// gap ..., empty for a continuous line.
///
/// ISO 128-20 gives the elements as multiples of the line width `d`: a dashed
/// line (type 02) is 12d dash and 3d gap; a chain line (type 04, long dash
/// dotted) 24d, 3d, a 0.5d dot, 3d; a phantom line (type 05, long dash double
/// dotted) 24d, 3d, 0.5d, 3d, 0.5d, 3d. Widths under 0.25 mm count as 0.25,
/// so thin hidden lines keep dashes one can still see on paper.
pub fn dash_pattern(line: LineType, width: f64) -> Vec<f64> {
    let d = width.max(0.25);
    match line {
        LineType::Continuous | LineType::Mark => Vec::new(),
        LineType::Dashed => vec![12.0 * d, 3.0 * d],
        LineType::Chain => vec![24.0 * d, 3.0 * d, 0.5 * d, 3.0 * d],
        LineType::Phantom => vec![24.0 * d, 3.0 * d, 0.5 * d, 3.0 * d, 0.5 * d, 3.0 * d],
    }
}

/// The counter-clockwise sweep of an arc from `start` to `end`, in (0, 2π]:
/// equal angles are a whole turn.
pub fn sweep(start: f64, end: f64) -> f64 {
    let s = (end - start).rem_euclid(TAU);
    if s <= 1e-12 {
        TAU
    } else {
        s
    }
}

/// `n + 1` points along an arc, from `start` counter-clockwise by `sweep`.
pub fn arc_points(center: DVec2, radius: f64, start: f64, sweep: f64, n: usize) -> Vec<DVec2> {
    let n = n.max(1);
    (0..=n)
        .map(|i| {
            let a = start + sweep * i as f64 / n as f64;
            center + radius * DVec2::new(a.cos(), a.sin())
        })
        .collect()
}

/// How many segments an arc needs so that no chord is further than `sag`
/// from it (the same units as `radius`), between 2 and 1024 for a turn.
pub fn arc_segments(radius: f64, sweep: f64, sag: f64) -> usize {
    if radius <= sag || sag <= 0.0 {
        return 2;
    }
    let step = 2.0 * (1.0 - sag / radius).clamp(-1.0, 1.0).acos();
    let per_turn = (TAU / step.max(1e-9)).ceil().clamp(8.0, 1024.0);
    ((per_turn * sweep / TAU).ceil() as usize).max(2)
}

/// Cubic Bézier pieces of an arc, each at most a quarter turn: start,
/// two control points, end. The control points sit at `4/3 tan(θ/4)` of the
/// radius along the tangents, which is the usual close fit of a circle.
pub fn arc_beziers(center: DVec2, radius: f64, start: f64, sweep: f64) -> Vec<[DVec2; 4]> {
    let n = (sweep / (TAU / 4.0) - 1e-9).ceil().max(1.0) as usize;
    let step = sweep / n as f64;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    (0..n)
        .map(|i| {
            let a0 = start + step * i as f64;
            let a1 = a0 + step;
            let (u0, u1) = (
                DVec2::new(a0.cos(), a0.sin()),
                DVec2::new(a1.cos(), a1.sin()),
            );
            let p0 = center + radius * u0;
            let p3 = center + radius * u1;
            [
                p0,
                p0 + radius * k * u0.perp(),
                p3 - radius * k * u1.perp(),
                p3,
            ]
        })
        .collect()
}

/// The hatch lines of an area: parallel lines at `angle` (radians from +x)
/// and `spacing` apart, clipped to the area by the even-odd rule (holes stay
/// empty). The lines lie on multiples of `spacing` from the sheet origin, so
/// two areas hatched alike line up. A pattern that would need more than
/// [`MAX_HATCH_LINES`] lines is widened until it does not.
pub fn hatch_lines(loops: &[Vec<DVec2>], angle: f64, spacing: f64) -> Vec<(DVec2, DVec2)> {
    let (c, s) = (angle.cos(), angle.sin());
    // Into the frame where the hatch lines run along x: (x, y) -> (u, v).
    let to = |p: DVec2| DVec2::new(p.x * c + p.y * s, -p.x * s + p.y * c);
    let back = |q: DVec2| DVec2::new(q.x * c - q.y * s, q.x * s + q.y * c);
    let edges: Vec<(DVec2, DVec2)> = loops
        .iter()
        .filter(|l| l.len() >= 3)
        .flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()])))
        .map(|(a, b)| (to(a), to(b)))
        .collect();
    if edges.is_empty() || !(spacing > 0.0) || !spacing.is_finite() {
        return Vec::new();
    }
    let (lo, hi) = edges
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), (a, b)| {
            (lo.min(a.y).min(b.y), hi.max(a.y).max(b.y))
        });
    if !(lo.is_finite() && hi.is_finite()) {
        return Vec::new();
    }
    let mut spacing = spacing;
    while (hi - lo) / spacing > MAX_HATCH_LINES as f64 {
        spacing *= 2.0;
    }
    let mut out = Vec::new();
    let first = (lo / spacing).ceil();
    let mut xs = Vec::new();
    // Counted: far from the origin one more is lost in the rounding.
    for k in 0..=MAX_HATCH_LINES {
        let v = (first + k as f64) * spacing;
        // A line beyond what a number can tell apart is the one before.
        if v.is_nan() || v > hi || spacing <= f64::EPSILON * v.abs() {
            break;
        }
        xs.clear();
        for (a, b) in &edges {
            // Half-open in v, so a vertex on the line counts once.
            if (a.y <= v) != (b.y <= v) {
                let t = (v - a.y) / (b.y - a.y);
                xs.push(a.x + t * (b.x - a.x));
            }
        }
        xs.sort_by(f64::total_cmp);
        for pair in xs.chunks_exact(2) {
            if pair[1] - pair[0] > 1e-9 {
                out.push((back(DVec2::new(pair[0], v)), back(DVec2::new(pair[1], v))));
            }
        }
    }
    out
}

/// Advance widths of Helvetica for the WinAnsi codes 32 to 126, in
/// thousandths of the font size (the standard metrics of the PDF base font).
const HELVETICA_ASCII: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, // ' '../
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, // 0..9
    278, 278, 584, 584, 584, 556, 1015, // :..@
    667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, // A..M
    722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, // N..Z
    278, 278, 278, 469, 556, 333, // [ \ ] ^ _ `
    556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, // a..m
    556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, // n..z
    334, 260, 334, 584, // { | } ~
];

/// The WinAnsi (Windows-1252) code of `c`, with the Turkish letters it lacks
/// written without their marks and the diameter sign as Ø; `?` for the rest.
pub fn win_ansi(c: char) -> u8 {
    let u = c as u32;
    match c {
        ' '..='~' => u as u8,
        '\u{a0}'..='\u{ff}' => u as u8,
        '€' => 0x80,
        '…' => 0x85,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        'ğ' => b'g',
        'Ğ' => b'G',
        'ş' => b's',
        'Ş' => b'S',
        'ı' => b'i',
        'İ' => b'I',
        '⌀' | '∅' => 0xd8,
        _ => b'?',
    }
}

/// The Helvetica width of WinAnsi code `b`, in thousandths of the font size.
pub fn helvetica_width(b: u8) -> u16 {
    match b {
        32..=126 => HELVETICA_ASCII[(b - 32) as usize],
        0x80 => 556,
        0x85 | 0x97 => 1000,
        0x91 | 0x92 => 222,
        0x93 | 0x94 => 333,
        0x95 => 350,
        0x96 => 556,
        0xb0 => 400,
        0xb1 | 0xd7 | 0xf7 => 584,
        0xb2 | 0xb3 | 0xb9 => 333,
        0xa9 | 0xae => 737,
        0xbc..=0xbe => 834,
        0xc0..=0xc5 | 0xc8..=0xcb | 0xdd | 0xde => 667,
        0xc6 => 1000,
        0xc7 | 0xd0 | 0xd1 | 0xd9..=0xdc => 722,
        0xcc..=0xcf | 0xec..=0xef => 278,
        0xd2..=0xd6 | 0xd8 => 778,
        0xdf | 0xf8 => 611,
        0xe6 => 889,
        0xe7 | 0xfd | 0xff => 500,
        _ => 556,
    }
}

/// The width of `text` set in Helvetica with capitals `height` high.
pub fn text_width(text: &str, height: f64) -> f64 {
    let size = height / CAP_HEIGHT;
    text.chars()
        .map(|c| helvetica_width(win_ansi(c)) as f64)
        .sum::<f64>()
        / 1000.0
        * size
}

/// The start of the baseline of a text `width` wide whose capitals are
/// `height` high, anchored at `at` and turned by `angle`: bottom anchors sit
/// on the baseline, top ones on the cap line, the centre halfway up the
/// capitals.
pub fn text_origin(at: DVec2, height: f64, angle: f64, anchor: Anchor, width: f64) -> DVec2 {
    let local = match anchor {
        Anchor::BottomLeft => DVec2::ZERO,
        Anchor::BottomCenter => DVec2::new(-width / 2.0, 0.0),
        Anchor::Center => DVec2::new(-width / 2.0, -height / 2.0),
        Anchor::TopLeft => DVec2::new(0.0, -height),
    };
    at + DVec2::from_angle(angle).rotate(local)
}

/// The corners of a text's box (baseline to cap line), counter-clockwise
/// from the start of the baseline.
pub fn text_box(at: DVec2, height: f64, angle: f64, anchor: Anchor, text: &str) -> [DVec2; 4] {
    let w = text_width(text, height);
    let o = text_origin(at, height, angle, anchor, w);
    let r = DVec2::from_angle(angle);
    [
        o,
        o + r.rotate(DVec2::new(w, 0.0)),
        o + r.rotate(DVec2::new(w, height)),
        o + r.rotate(DVec2::new(0.0, height)),
    ]
}

fn segment_distance(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let t = if ab.length_squared() > 0.0 {
        ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a + t * ab)
}

fn ring_distance(p: DVec2, ring: &[DVec2], closed: bool) -> f64 {
    let n = ring.len();
    match n {
        0 => f64::INFINITY,
        1 => p.distance(ring[0]),
        _ => {
            let segments = if closed { n } else { n - 1 };
            (0..segments)
                .map(|i| segment_distance(p, ring[i], ring[(i + 1) % n]))
                .fold(f64::INFINITY, f64::min)
        }
    }
}

/// Is `p` inside the loops by the even-odd rule?
pub fn inside(p: DVec2, loops: &[Vec<DVec2>]) -> bool {
    let mut odd = false;
    for l in loops {
        let n = l.len();
        for i in 0..n {
            let (a, b) = (l[i], l[(i + 1) % n]);
            if (a.y <= p.y) != (b.y <= p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                odd = !odd;
            }
        }
    }
    odd
}

/// The distance from `p` to what `prim` draws: its line, or 0 inside an
/// area or a text's box.
pub fn distance(prim: &Prim, p: DVec2) -> f64 {
    match prim {
        Prim::Line { a, b } => segment_distance(p, *a, *b),
        Prim::Circle { center, radius } => (p.distance(*center) - radius).abs(),
        Prim::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let d = p - *center;
            let s = sweep(*start, *end);
            if sweep(*start, d.y.atan2(d.x)) <= s || s >= TAU {
                (d.length() - radius).abs()
            } else {
                let at = |a: f64| *center + *radius * DVec2::new(a.cos(), a.sin());
                p.distance(at(*start)).min(p.distance(at(*end)))
            }
        }
        Prim::Polyline { points, closed } => ring_distance(p, points, *closed),
        Prim::Text {
            at,
            height,
            angle,
            anchor,
            text,
        } => {
            let corners = text_box(*at, *height, *angle, *anchor, text).to_vec();
            if inside(p, std::slice::from_ref(&corners)) {
                0.0
            } else {
                ring_distance(p, &corners, true)
            }
        }
        Prim::Area { loops, .. } => {
            if inside(p, loops) {
                0.0
            } else {
                loops
                    .iter()
                    .map(|l| ring_distance(p, l, true))
                    .fold(f64::INFINITY, f64::min)
            }
        }
    }
}

/// A hand-built A4 landscape sheet with one of every primitive and line
/// type: a frame, a title block, a front view with hidden and axis lines, a
/// hatched section and text. For the writers' and the canvas's tests and
/// for trying the canvas before drawings can be made.
pub fn sample_sheet() -> Sheet {
    let v = DVec2::new;
    let pen = |line, width: f64| Pen {
        line,
        width,
        color: [0, 0, 0],
    };
    let thick = pen(LineType::Continuous, 0.5);
    let thin = pen(LineType::Continuous, 0.25);
    let stroke = |prim, pen| Stroke { prim, pen };
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| Prim::Polyline {
        points: vec![v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)],
        closed: true,
    };
    let text = |x: f64, y: f64, h: f64, anchor, t: &str| Prim::Text {
        at: v(x, y),
        height: h,
        angle: 0.0,
        anchor,
        text: t.to_string(),
    };
    let mut strokes = vec![
        // Frame and title block.
        stroke(rect(10.0, 10.0, 287.0, 200.0), thick),
        stroke(rect(187.0, 10.0, 287.0, 40.0), thick),
        stroke(
            Prim::Line {
                a: v(187.0, 25.0),
                b: v(287.0, 25.0),
            },
            thin,
        ),
        stroke(text(190.0, 30.0, 5.0, Anchor::BottomLeft, "Bracket"), thin),
        stroke(
            text(237.0, 17.5, 3.5, Anchor::Center, "Scale 1:1  Sheet.1  A4"),
            thin,
        ),
        // Front view: a plate with a hole and a rounded corner.
        stroke(
            Prim::Polyline {
                points: vec![v(40.0, 80.0), v(120.0, 80.0), v(120.0, 120.0)],
                closed: false,
            },
            thick,
        ),
        stroke(
            Prim::Arc {
                center: v(110.0, 120.0),
                radius: 10.0,
                start: 0.0,
                end: std::f64::consts::FRAC_PI_2,
            },
            thick,
        ),
        stroke(
            Prim::Polyline {
                points: vec![v(110.0, 130.0), v(40.0, 130.0), v(40.0, 80.0)],
                closed: false,
            },
            thick,
        ),
        stroke(
            Prim::Circle {
                center: v(70.0, 105.0),
                radius: 8.0,
            },
            thick,
        ),
        // The hole seen through: hidden lines, and its axes.
        stroke(
            Prim::Line {
                a: v(62.0, 60.0),
                b: v(62.0, 75.0),
            },
            pen(LineType::Dashed, 0.25),
        ),
        stroke(
            Prim::Line {
                a: v(78.0, 60.0),
                b: v(78.0, 75.0),
            },
            pen(LineType::Dashed, 0.25),
        ),
        stroke(
            Prim::Line {
                a: v(58.0, 105.0),
                b: v(82.0, 105.0),
            },
            pen(LineType::Chain, 0.18),
        ),
        stroke(
            Prim::Line {
                a: v(70.0, 93.0),
                b: v(70.0, 117.0),
            },
            pen(LineType::Chain, 0.18),
        ),
        stroke(
            Prim::Line {
                a: v(30.0, 140.0),
                b: v(130.0, 140.0),
            },
            pen(LineType::Phantom, 0.18),
        ),
        // Section A-A: a hatched ring.
        stroke(
            Prim::Area {
                loops: vec![
                    vec![
                        v(150.0, 80.0),
                        v(170.0, 80.0),
                        v(170.0, 130.0),
                        v(150.0, 130.0),
                    ],
                    vec![
                        v(155.0, 97.0),
                        v(165.0, 97.0),
                        v(165.0, 113.0),
                        v(155.0, 113.0),
                    ],
                ],
                pattern: Some((std::f64::consts::FRAC_PI_4, 2.5)),
            },
            thin,
        ),
        stroke(rect(150.0, 80.0, 170.0, 130.0), thick),
        stroke(
            Prim::Area {
                loops: vec![vec![v(245.0, 150.0), v(255.0, 150.0), v(250.0, 160.0)]],
                pattern: None,
            },
            thin,
        ),
        stroke(
            text(160.0, 72.0, 3.5, Anchor::BottomCenter, "Section A-A"),
            thin,
        ),
        stroke(
            Prim::Text {
                at: v(25.0, 105.0),
                height: 3.5,
                angle: std::f64::consts::FRAC_PI_2,
                anchor: Anchor::Center,
                text: "Ø16 ±0.1 40°".to_string(),
            },
            thin,
        ),
        stroke(text(40.0, 190.0, 2.5, Anchor::TopLeft, "Front view"), thin),
    ];
    strokes[4].pen.color = [0, 0, 160];
    Sheet {
        size: v(297.0, 210.0),
        strokes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dash_patterns_follow_iso_128() {
        assert!(dash_pattern(LineType::Continuous, 0.5).is_empty());
        assert_eq!(dash_pattern(LineType::Dashed, 0.5), vec![6.0, 1.5]);
        assert_eq!(dash_pattern(LineType::Chain, 0.5).len(), 4);
        assert_eq!(dash_pattern(LineType::Phantom, 0.1)[0], 6.0);
    }

    #[test]
    fn hatch_lines_skip_holes_and_line_up() {
        let square = |a: f64, b: f64| {
            vec![
                DVec2::new(a, a),
                DVec2::new(b, a),
                DVec2::new(b, b),
                DVec2::new(a, b),
            ]
        };
        let lines = hatch_lines(&[square(0.0, 10.0), square(4.0, 6.0)], 0.0, 1.0);
        // y = 0..9 (half open: the bottom edge counts, the top does not),
        // two pieces at y = 4 and 5 where the hole cuts them.
        assert_eq!(lines.len(), 10 + 2);
        for (a, b) in &lines {
            assert_eq!(a.y, b.y);
            assert_eq!(a.y.fract(), 0.0);
            let mid = (*a + *b) / 2.0;
            assert!(inside(mid, &[square(0.0, 10.0), square(4.0, 6.0)]));
        }
    }

    /// Far from the origin a step of the spacing is no step any more.
    #[test]
    fn hatch_lines_end_wherever_the_area_lies() {
        for at in [1e12, 1e17, 1e300, f64::INFINITY, f64::NAN] {
            let corners = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
            let area = corners.map(|(x, y)| DVec2::new(x, at + y)).to_vec();
            let lines = hatch_lines(&[area], 0.0, 1.0);
            assert!(lines.len() <= 10, "{at}: {}", lines.len());
        }
    }

    #[test]
    fn beziers_stay_on_the_circle_and_arcs_measure_their_sweep() {
        assert!((sweep(0.0, 0.0) - TAU).abs() < 1e-12);
        assert!((sweep(3.0, 1.0) - (TAU - 2.0)).abs() < 1e-12);
        let pieces = arc_beziers(DVec2::ZERO, 10.0, 0.0, TAU);
        assert_eq!(pieces.len(), 4);
        for [p0, c1, c2, p3] in pieces {
            let mid = 0.125 * (p0 + 3.0 * c1 + 3.0 * c2 + p3);
            assert!((mid.length() - 10.0).abs() < 0.01);
        }
    }

    #[test]
    fn text_metrics_and_distances() {
        assert!((text_width("H", CAP_HEIGHT) - 0.722).abs() < 1e-12);
        let o = text_origin(DVec2::ZERO, 2.0, 0.0, Anchor::Center, 10.0);
        assert_eq!(o, DVec2::new(-5.0, -1.0));
        let line = Prim::Line {
            a: DVec2::ZERO,
            b: DVec2::new(10.0, 0.0),
        };
        assert_eq!(distance(&line, DVec2::new(5.0, 3.0)), 3.0);
        let arc = Prim::Arc {
            center: DVec2::ZERO,
            radius: 5.0,
            start: 0.0,
            end: std::f64::consts::FRAC_PI_2,
        };
        assert!((distance(&arc, DVec2::new(0.0, 6.0)) - 1.0).abs() < 1e-12);
        assert!((distance(&arc, DVec2::new(0.0, -5.0)) - 50f64.sqrt()).abs() < 1e-9);
        assert_eq!(win_ansi('ş'), b's');
        assert_eq!(win_ansi('Ø'), 0xd8);
        assert_eq!(sample_sheet().size, DVec2::new(297.0, 210.0));
    }
}
