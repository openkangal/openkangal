// SPDX-License-Identifier: AGPL-3.0-or-later
//! Geometrical tolerancing (ISO 1101, ISO 5459): the 14 characteristic
//! symbols drawn as geometry, feature control frames, datum feature
//! triangles with their letters, and datum targets.

use super::arrow::ArrowKind;
use super::{circle, fill, line, perp, polyline, unit, Style};
use glam::DVec2;
use kangal_exchange::export::sheet2d::text_width;
use kangal_kernel::draw2d::{Anchor, LineType, Pen, Prim, Stroke};
pub use kangal_notes::{Characteristic, DatumRef, Material};

/// The characteristic's symbol drawn in a square of side `size` centred
/// on `center`.
pub fn characteristic_symbol(c: Characteristic, center: DVec2, size: f64, pen: Pen) -> Vec<Stroke> {
    let h = size / 2.0;
    let p = |x: f64, y: f64| center + DVec2::new(x * h, y * h);
    let slant = 60f64.to_radians();
    use Characteristic::*;
    match c {
        Straightness => vec![line(p(-1.0, 0.0), p(1.0, 0.0), pen)],
        Flatness => {
            let k = 0.5 / slant.tan();
            vec![polyline(
                vec![
                    p(-1.0, -0.5),
                    p(1.0 - 2.0 * k, -0.5),
                    p(1.0, 0.5),
                    p(-1.0 + 2.0 * k, 0.5),
                ],
                true,
                pen,
            )]
        }
        Roundness => vec![circle(center, 0.8 * h, pen)],
        Cylindricity => {
            let r = 0.6 * h;
            // Two parallel lines at 60°, tangent to the circle on either side.
            let d = DVec2::from_angle(slant);
            let n = perp(d);
            let l = 1.0 * h / slant.sin();
            vec![
                circle(center, r, pen),
                line(center + n * r - d * l, center + n * r + d * l, pen),
                line(center - n * r - d * l, center - n * r + d * l, pen),
            ]
        }
        LineProfile => vec![Stroke {
            prim: Prim::Arc {
                center: p(0.0, -0.4),
                radius: 0.9 * h,
                start: 0.0,
                end: std::f64::consts::PI,
            },
            pen,
        }],
        SurfaceProfile => vec![
            Stroke {
                prim: Prim::Arc {
                    center: p(0.0, -0.4),
                    radius: 0.9 * h,
                    start: 0.0,
                    end: std::f64::consts::PI,
                },
                pen,
            },
            line(p(-0.9, -0.4), p(0.9, -0.4), pen),
        ],
        Parallelism => {
            let d = DVec2::from_angle(slant) * (h / slant.sin());
            vec![
                line(p(-0.35, 0.0) - d, p(-0.35, 0.0) + d, pen),
                line(p(0.35, 0.0) - d, p(0.35, 0.0) + d, pen),
            ]
        }
        Perpendicularity => vec![
            line(p(-1.0, -1.0), p(1.0, -1.0), pen),
            line(p(0.0, -1.0), p(0.0, 1.0), pen),
        ],
        Angularity => {
            let rise = DVec2::from_angle(30f64.to_radians()) * (2.0 * h / 30f64.to_radians().cos());
            vec![
                line(p(-1.0, -0.6), p(1.0, -0.6), pen),
                line(p(-1.0, -0.6), p(-1.0, -0.6) + rise, pen),
            ]
        }
        Position => vec![
            circle(center, 0.6 * h, pen),
            line(p(-1.0, 0.0), p(1.0, 0.0), pen),
            line(p(0.0, -1.0), p(0.0, 1.0), pen),
        ],
        Concentricity => vec![circle(center, 0.9 * h, pen), circle(center, 0.45 * h, pen)],
        Symmetry => vec![
            line(p(-1.0, 0.0), p(1.0, 0.0), pen),
            line(p(-0.6, 0.5), p(0.6, 0.5), pen),
            line(p(-0.6, -0.5), p(0.6, -0.5), pen),
        ],
        CircularRunout => runout_arrow(p(-0.3, -1.0), p(0.5, 0.9), h, pen),
        TotalRunout => {
            let mut v = runout_arrow(p(-0.8, -0.8), p(-0.1, 0.9), h, pen);
            v.extend(runout_arrow(p(0.1, -0.8), p(0.8, 0.9), h, pen));
            v.push(line(p(-1.0, -0.8), p(0.4, -0.8), pen));
            v
        }
    }
}

/// A slanted arrow from `a` to `b` with a filled head of length `0.6 * h`.
fn runout_arrow(a: DVec2, b: DVec2, h: f64, pen: Pen) -> Vec<Stroke> {
    let d = unit(b - a);
    let len = 0.6 * h;
    let w = len * 15f64.to_radians().tan() * 1.6;
    let base = b - d * len;
    vec![
        line(a, base, pen),
        fill(vec![b, base + perp(d) * w, base - perp(d) * w], pen),
    ]
}

/// What else is said of a tolerance, after its value: a letter in a circle
/// with a value of its own or without (Ⓟ 10), or plain letters (CZ).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub letters: String,
    pub value: String,
    pub circled: bool,
}

impl Mark {
    fn width(&self, style: &Style) -> f64 {
        let h = style.text_height;
        let sign = match self.circled {
            true => 1.6 * h,
            false => text_width(&self.letters, h),
        };
        let value = match self.value.is_empty() {
            true => 0.0,
            false => style.text_gap + text_width(&self.value, h),
        };
        style.text_gap + sign + value
    }

    /// It with its left end at `at`, the middle of its height.
    fn strokes(&self, at: DVec2, style: &Style) -> Vec<Stroke> {
        let h = style.text_height;
        let mut x = style.text_gap;
        let mut out = Vec::new();
        let write = |x: f64, said: &str| {
            let foot = at + DVec2::new(x, -h / 2.0);
            super::text(foot, h, 0.0, Anchor::BottomLeft, said, style.thin)
        };
        if self.circled {
            let c = at + DVec2::X * (x + 0.8 * h);
            out.extend(circled(&self.letters, c, style));
            x += 1.6 * h;
        } else {
            out.push(write(x, &self.letters));
            x += text_width(&self.letters, h);
        }
        if !self.value.is_empty() {
            out.push(write(x + style.text_gap, &self.value));
        }
        out
    }
}

/// What a feature control frame says.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlFrame {
    pub characteristic: Characteristic,
    /// The tolerance zone is a cylinder (writes Ø before the value).
    pub diameter_zone: bool,
    /// The zone is a ball (writes SØ before the value).
    pub ball_zone: bool,
    /// The tolerance value as written ("0.05").
    pub value: String,
    pub modifier: Option<Material>,
    /// What follows the value and its modifier.
    pub marks: Vec<Mark>,
    /// Primary, secondary, tertiary datums.
    pub datums: Vec<DatumRef>,
}

/// The frame's cell height: twice the text height (ISO 1101).
pub fn frame_height(style: &Style) -> f64 {
    2.0 * style.text_height
}

/// The width of a cell holding text with an optional circled modifier.
fn cell_width(text: &str, modifier: Option<Material>, style: &Style) -> f64 {
    let h = style.text_height;
    let m = if modifier.is_some() {
        1.6 * h + style.text_gap
    } else {
        0.0
    };
    (text_width(text, h) + m + h).max(frame_height(style))
}

/// A letter in a circle centred at `c`.
fn circled(letter: &str, c: DVec2, style: &Style) -> Vec<Stroke> {
    let h = style.text_height;
    vec![
        circle(c, 0.8 * h, style.thin),
        super::text(c, 0.8 * h, 0.0, Anchor::Center, letter, style.thin),
    ]
}

/// Text and optional modifier laid out in the cell starting at `x0`.
fn cell_content(
    text: &str,
    modifier: Option<Material>,
    x0: f64,
    w: f64,
    y_mid: f64,
    origin: DVec2,
    style: &Style,
) -> Vec<Stroke> {
    let h = style.text_height;
    let tw = text_width(text, h);
    let mw = if modifier.is_some() {
        1.6 * h + style.text_gap
    } else {
        0.0
    };
    let start = x0 + (w - tw - mw) / 2.0;
    let mut out = vec![super::text(
        origin + DVec2::new(start, y_mid - h / 2.0),
        h,
        0.0,
        Anchor::BottomLeft,
        text,
        style.thin,
    )];
    if let Some(m) = modifier {
        out.extend(circled(
            m.letter(),
            origin + DVec2::new(start + tw + style.text_gap + 0.8 * h, y_mid),
            style,
        ));
    }
    out
}

/// The width of a feature control frame.
pub fn control_frame_width(frame: &ControlFrame, style: &Style) -> f64 {
    let hh = frame_height(style);
    let value = tolerance_text(frame);
    hh + cell_width(&value, frame.modifier, style)
        + frame.marks.iter().map(|m| m.width(style)).sum::<f64>()
        + frame
            .datums
            .iter()
            .map(|d| cell_width(&d.letter, d.modifier, style))
            .sum::<f64>()
}

fn tolerance_text(frame: &ControlFrame) -> String {
    if frame.ball_zone {
        format!("SØ{}", frame.value)
    } else if frame.diameter_zone {
        format!("Ø{}", frame.value)
    } else {
        frame.value.clone()
    }
}

/// A feature control frame with its lower left corner at `at`: the
/// characteristic cell, the tolerance cell (Ø, value, modifier) and one cell
/// per datum.
pub fn control_frame(frame: &ControlFrame, at: DVec2, style: &Style) -> Vec<Stroke> {
    let hh = frame_height(style);
    let total = control_frame_width(frame, style);
    let mut out = vec![polyline(
        vec![
            at,
            at + DVec2::new(total, 0.0),
            at + DVec2::new(total, hh),
            at + DVec2::new(0.0, hh),
        ],
        true,
        style.thin,
    )];
    let mid = hh / 2.0;
    out.extend(characteristic_symbol(
        frame.characteristic,
        at + DVec2::new(hh / 2.0, mid),
        style.text_height,
        style.thin,
    ));
    let mut x = hh;
    let mut cells = vec![(tolerance_text(frame), frame.modifier)];
    cells.extend(frame.datums.iter().map(|d| (d.letter.clone(), d.modifier)));
    for (i, (text, modifier)) in cells.into_iter().enumerate() {
        out.push(line(
            at + DVec2::new(x, 0.0),
            at + DVec2::new(x, hh),
            style.thin,
        ));
        let w = cell_width(&text, modifier, style);
        out.extend(cell_content(&text, modifier, x, w, mid, at, style));
        x += w;
        // The marks stand in the cell of the value, which is that much wider.
        for m in frame.marks.iter().filter(|_| i == 0) {
            let from = at + DVec2::new(x - style.text_height / 2.0, mid);
            out.extend(m.strokes(from, style));
            x += m.width(style);
        }
    }
    out
}

/// A datum feature indicator: a filled triangle standing on the feature at
/// `foot` (its base along the feature, perpendicular to the leader), a
/// leader towards `frame_at`, and the square frame with the letter centred
/// at `frame_at`.
pub fn datum_feature(
    foot: DVec2,
    frame_at: DVec2,
    letter: &str,
    filled: bool,
    style: &Style,
) -> Vec<Stroke> {
    let h = style.text_height;
    let side = 2.0 * h;
    let d = unit(frame_at - foot);
    let n = perp(d);
    let tri_h = 0.9 * h;
    let half_base = tri_h / 3f64.sqrt();
    let apex = foot + d * tri_h;
    let tri = vec![foot + n * half_base, foot - n * half_base, apex];
    let mut out = vec![if filled {
        fill(tri, style.thin)
    } else {
        polyline(tri, true, style.thin)
    }];
    // The leader meets the square on the side facing the triangle.
    let to = frame_at - foot;
    let half = side / 2.0;
    let t = half / to.x.abs().max(to.y.abs()).max(1e-9);
    let edge = frame_at - to * t;
    if (edge - foot).dot(d) > tri_h {
        out.push(line(apex, edge, style.thin));
    }
    out.push(polyline(
        vec![
            frame_at + DVec2::new(-half, -half),
            frame_at + DVec2::new(half, -half),
            frame_at + DVec2::new(half, half),
            frame_at + DVec2::new(-half, half),
        ],
        true,
        style.thin,
    ));
    out.push(super::text(
        frame_at,
        h,
        0.0,
        Anchor::Center,
        letter,
        style.thin,
    ));
    out
}

/// The kind of datum target (ISO 5459).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TargetKind {
    /// A point, marked with a cross.
    Point,
    /// A line from the target point to the given end, marked with crosses
    /// joined by a line.
    Line(DVec2),
    /// A circular area of the given radius, outlined with a phantom line and
    /// hatched.
    Area(f64),
}

/// The diameter of a datum target frame circle (three text heights).
pub fn target_diameter(style: &Style) -> f64 {
    3.0 * style.text_height
}

/// A datum target: the target mark at `target`, a leader to the frame
/// circle centred at `frame_at`, the circle split by a horizontal line with
/// the label ("A1") below and the optional area size ("Ø4") above.
pub fn datum_target(
    target: DVec2,
    kind: TargetKind,
    frame_at: DVec2,
    label: &str,
    area: &str,
    style: &Style,
) -> Vec<Stroke> {
    let h = style.text_height;
    let r = target_diameter(style) / 2.0;
    let wide = Pen {
        width: style.frame.width.max(0.5),
        ..style.thin
    };
    let cross = |c: DVec2, out: &mut Vec<Stroke>| {
        let a = 0.6 * h;
        out.push(line(c + DVec2::new(-a, -a), c + DVec2::new(a, a), wide));
        out.push(line(c + DVec2::new(-a, a), c + DVec2::new(a, -a), wide));
    };
    let mut out = Vec::new();
    match kind {
        TargetKind::Point => cross(target, &mut out),
        TargetKind::Line(end) => {
            cross(target, &mut out);
            cross(end, &mut out);
            out.push(line(target, end, wide));
        }
        TargetKind::Area(radius) => {
            let n = 48;
            let pts: Vec<DVec2> = (0..n)
                .map(|i| {
                    target + DVec2::from_angle(std::f64::consts::TAU * i as f64 / n as f64) * radius
                })
                .collect();
            out.push(Stroke {
                prim: Prim::Area {
                    loops: vec![pts.clone()],
                    pattern: Some((45f64.to_radians(), 1.0)),
                },
                pen: style.thin,
            });
            out.push(polyline(
                pts,
                true,
                Pen {
                    line: LineType::Phantom,
                    ..style.thin
                },
            ));
        }
    }
    let d = target - frame_at;
    if d.length() > r {
        let start = frame_at + unit(d) * r;
        out.extend(super::annotation::leader(
            &[start, target],
            ArrowKind::None,
            style,
        ));
    }
    out.push(circle(frame_at, r, style.thin));
    out.push(line(
        frame_at - DVec2::X * r,
        frame_at + DVec2::X * r,
        style.thin,
    ));
    let sh = h * 0.8;
    out.push(super::text(
        frame_at - DVec2::Y * (r / 2.0),
        sh,
        0.0,
        Anchor::Center,
        label,
        style.thin,
    ));
    if !area.is_empty() {
        out.push(super::text(
            frame_at + DVec2::Y * (r / 2.0),
            sh,
            0.0,
            Anchor::Center,
            area,
            style.thin,
        ));
    }
    out
}

/// Where the leader of a frame at `at` turns towards `target`.
pub fn leader_knee(at: DVec2, target: DVec2, style: &Style) -> DVec2 {
    let start = at + DVec2::Y * (frame_height(style) / 2.0);
    DVec2::new(target.x.min(start.x - style.text_height), start.y)
}

/// A frame attached to a feature: a leader from the frame's left end to
/// `target`, ending in an arrow (ISO 1101 tolerance indicator).
pub fn control_frame_with_leader(
    frame: &ControlFrame,
    at: DVec2,
    target: DVec2,
    style: &Style,
) -> Vec<Stroke> {
    let mut out = control_frame(frame, at, style);
    let start = at + DVec2::Y * (frame_height(style) / 2.0);
    let knee = leader_knee(at, target, style);
    out.extend(super::annotation::leader(
        &[target, knee, start],
        ArrowKind::Filled,
        style,
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_characteristic_draws_geometry_without_text() {
        for c in Characteristic::ALL {
            let s = characteristic_symbol(c, DVec2::ZERO, 3.5, Pen::default());
            assert!(!s.is_empty(), "{c:?}");
            assert!(
                s.iter().all(|s| !matches!(s.prim, Prim::Text { .. })),
                "{c:?}"
            );
        }
    }

    #[test]
    fn frame_cells_and_texts() {
        let s = Style::default();
        let f = ControlFrame {
            characteristic: Characteristic::Position,
            diameter_zone: true,
            ball_zone: false,
            value: "0.1".into(),
            modifier: Some(Material::Max),
            marks: Vec::new(),
            datums: vec![DatumRef::new("A"), DatumRef::new("B")],
        };
        let out = control_frame(&f, DVec2::ZERO, &s);
        let texts: Vec<&str> = out
            .iter()
            .filter_map(|s| match &s.prim {
                Prim::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["Ø0.1", "M", "A", "B"]);
        let Prim::Polyline { points, .. } = &out[0].prim else {
            panic!()
        };
        assert!((points[1].x - control_frame_width(&f, &s)).abs() < 1e-9);
        assert!((points[2].y - 7.0).abs() < 1e-9);
        // A projected zone and a common one: the cell of the value grows.
        let mark = |letters: &str, value: &str, circled| Mark {
            letters: letters.into(),
            value: value.into(),
            circled,
        };
        let more = ControlFrame {
            ball_zone: true,
            marks: vec![mark("P", "10", true), mark("CZ", "", false)],
            ..f.clone()
        };
        let texts: Vec<String> = control_frame(&more, DVec2::ZERO, &s)
            .into_iter()
            .filter_map(|s| match s.prim {
                Prim::Text { text, .. } => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["SØ0.1", "M", "P", "10", "CZ", "A", "B"]);
        assert!(control_frame_width(&more, &s) > control_frame_width(&f, &s) + 5.0);
    }

    #[test]
    fn datum_feature_and_targets() {
        let s = Style::default();
        let d = datum_feature(DVec2::ZERO, DVec2::new(0.0, 20.0), "A", true, &s);
        assert!(matches!(d[0].prim, Prim::Area { .. }));
        assert!(d
            .iter()
            .any(|s| matches!(&s.prim, Prim::Text { text, .. } if text == "A")));
        let t = datum_target(
            DVec2::ZERO,
            TargetKind::Point,
            DVec2::new(20.0, 20.0),
            "A1",
            "",
            &s,
        );
        assert!(t
            .iter()
            .any(|s| matches!(&s.prim, Prim::Text { text, .. } if text == "A1")));
        let a = datum_target(
            DVec2::ZERO,
            TargetKind::Area(3.0),
            DVec2::new(20.0, 20.0),
            "B2",
            "Ø6",
            &s,
        );
        assert!(a.iter().any(|s| s.pen.line == LineType::Phantom));
        assert!(a
            .iter()
            .any(|s| matches!(&s.prim, Prim::Text { text, .. } if text == "Ø6")));
    }
}
