// SPDX-License-Identifier: AGPL-3.0-or-later
//! A drawing sheet as a PNG without a window (`render_shaded` of a drawing):
//! lines with their widths and types, hatches, filled areas and texts, as
//! the PDF has them. Everything is an area filled by the even-odd rule.

use crate::shade::{encode, MAX_SIZE};
use kangal_core::export::dashes::Dashes;
use kangal_core::export::sheet2d;
use kangal_core::kernel::draw2d::{Pen, Prim, Sheet};
use kangal_core::kernel::interrupt;
use kangal_core::text_outline::{self, OWN_FONT};
use kangal_core::DVec2;

/// Pixels computed for each one of the picture, along each side.
const FINE: usize = 2;
/// The thinnest line, in computed pixels: thinner ones would fade.
const THINNEST: f64 = 1.6;

struct Paper {
    size: [usize; 2],
    rgb: Vec<u8>,
    /// Computed pixels of a millimetre.
    scale: f64,
    /// The height of the sheet, mm.
    top: f64,
}

/// `sheet` as a PNG whose longer side has `size` pixels.
pub fn png(sheet: &Sheet, size: u32) -> Result<Vec<u8>, String> {
    let long = sheet.size.max_element();
    if !(long.is_finite() && sheet.size.min_element() > 0.0) {
        return Err("the sheet has no size".into());
    }
    let per_mm = f64::from(size.clamp(1, MAX_SIZE)) / long;
    if !per_mm.is_finite() {
        return Err("the sheet is too small to be drawn".into());
    }
    let out = [sheet.size.x, sheet.size.y].map(|v| (v * per_mm).round().max(1.0) as usize);
    let fine = out.map(|v| v * FINE);
    let mut paper = Paper {
        size: fine,
        rgb: vec![255; fine[0] * fine[1] * 3],
        scale: per_mm * FINE as f64,
        top: sheet.size.y,
    };
    for s in &sheet.strokes {
        interrupt::stopped();
        paper.draw(&s.prim, &s.pen);
    }
    encode(out.map(|v| v as u32), &paper.picture())
}

impl Paper {
    fn draw(&mut self, prim: &Prim, pen: &Pen) {
        match prim {
            Prim::Line { a, b } => self.line(&[*a, *b], pen),
            Prim::Polyline { points, closed } => {
                let mut points = points.clone();
                if *closed {
                    points.extend(points.first().copied());
                }
                self.line(&points, pen);
            }
            Prim::Circle { center, radius } => self.arc(*center, *radius, [0.0, 0.0], pen),
            Prim::Arc {
                center,
                radius,
                start,
                end,
            } => self.arc(*center, *radius, [*start, *end], pen),
            Prim::Area { loops, pattern } => match pattern {
                Some((angle, spacing)) => {
                    for (a, b) in sheet2d::hatch_lines(loops, *angle, *spacing) {
                        self.line(&[a, b], pen);
                    }
                }
                None => self.fill(loops, pen.color),
            },
            Prim::Text {
                at,
                height,
                angle,
                anchor,
                text,
            } => {
                let width = sheet2d::text_width(text, *height);
                let from = sheet2d::text_origin(*at, *height, *angle, *anchor, width);
                let turn = DVec2::from_angle(*angle);
                let letters: Vec<Vec<DVec2>> = letters(text, *height, width)
                    .into_iter()
                    .map(|l| l.into_iter().map(|p| from + turn.rotate(p)).collect())
                    .collect();
                self.fill(&letters, pen.color);
            }
        }
    }

    fn arc(&mut self, center: DVec2, radius: f64, [start, end]: [f64; 2], pen: &Pen) {
        let sweep = sheet2d::sweep(start, end);
        let n = sheet2d::arc_segments(radius, sweep, 0.3 / self.scale);
        let points = sheet2d::arc_points(center, radius, start, sweep, n);
        self.line(&points, pen);
    }

    fn line(&mut self, points: &[DVec2], pen: &Pen) {
        let half = 0.5 * pen.width.max(THINNEST / self.scale);
        let pattern = sheet2d::dash_pattern(pen.line, pen.width);
        // The corners of a line are filled by the pieces reaching over them;
        // the gaps of a dashed one stay as they are.
        let over = if pattern.is_empty() { half } else { 0.0 };
        // Only what lies on the paper is cut into dashes.
        let paper = DVec2::new(self.size[0] as f64 / self.scale, self.top);
        let round = DVec2::splat(2.0 * half);
        let mut dashes = Dashes::new(&pattern);
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let long = a.distance(b);
            let seen = within([a, b], -round, paper + round).unwrap_or([0.0, 0.0]);
            let along = (b - a).normalize_or_zero() * half;
            let (side, more) = (along.perp(), along * (over / half));
            for dash in dashes.next(long, seen.map(|t| t * long)) {
                let [a, b] = dash.map(|t| a.lerp(b, t / long));
                let (a, b) = (a - more, b + more);
                self.fill(&[vec![a - side, b - side, b + side, a + side]], pen.color);
            }
        }
    }

    /// Fills the area inside `loops` (sheet coordinates), holes left out.
    fn fill(&mut self, loops: &[Vec<DVec2>], colour: [u8; 3]) {
        let px = |p: &DVec2| DVec2::new(p.x, self.top - p.y) * self.scale;
        let mut sides: Vec<[DVec2; 2]> = Vec::new();
        for l in loops {
            let next = l.iter().cycle().skip(1);
            sides.extend(l.iter().zip(next).map(|(a, b)| [px(a), px(b)]));
        }
        sides.retain(|s| s[0].is_finite() && s[1].is_finite() && s[0].y != s[1].y);
        let lo = sides.iter().flatten().map(|p| p.y).fold(f64::MAX, f64::min);
        let hi = sides.iter().flatten().map(|p| p.y).fold(f64::MIN, f64::max);
        let [w, h] = self.size;
        let mut cuts: Vec<f64> = Vec::new();
        for y in first(lo, h)..first(hi, h) {
            let at = y as f64 + 0.5;
            cuts.clear();
            for [a, b] in &sides {
                if (a.y <= at) != (b.y <= at) {
                    cuts.push(a.x + (at - a.y) / (b.y - a.y) * (b.x - a.x));
                }
            }
            cuts.sort_by(f64::total_cmp);
            for pair in cuts.chunks_exact(2) {
                for x in first(pair[0], w)..first(pair[1], w) {
                    let i = (y * w + x) * 3;
                    self.rgb[i..i + 3].copy_from_slice(&colour);
                }
            }
        }
    }

    /// The mean of the computed pixels, row by row.
    fn picture(&self) -> Vec<u8> {
        let [w, h] = self.size;
        let mut out = Vec::with_capacity(self.rgb.len() / (FINE * FINE));
        for y in (0..h).step_by(FINE) {
            for x in (0..w).step_by(FINE) {
                for c in 0..3 {
                    let row = |dy: usize| ((y + dy) * w + x) * 3 + c;
                    let sum: usize = (0..FINE)
                        .flat_map(|dy| (0..FINE).map(move |dx| row(dy) + dx * 3))
                        .map(|i| usize::from(self.rgb[i]))
                        .sum();
                    out.push((sum / (FINE * FINE)) as u8);
                }
            }
        }
        out
    }
}

/// The first of `n` pixels whose middle is not before `v`.
fn first(v: f64, n: usize) -> usize {
    (v - 0.5).ceil().clamp(0.0, n as f64) as usize
}

/// Between which shares of its length the line `a b` lies in the box from
/// `lo` to `hi`; `None`: nowhere, or it is no line.
fn within([a, b]: [DVec2; 2], lo: DVec2, hi: DVec2) -> Option<[f64; 2]> {
    let (mut from, mut to) = (0.0f64, 1.0f64);
    let way = b - a;
    if !way.is_finite() {
        return None;
    }
    for k in 0..2 {
        if way[k] == 0.0 {
            if a[k] < lo[k] || a[k] > hi[k] {
                return None;
            }
            continue;
        }
        let ends = [(lo[k] - a[k]) / way[k], (hi[k] - a[k]) / way[k]];
        from = from.max(ends[0].min(ends[1]));
        to = to.min(ends[0].max(ends[1]));
    }
    (from < to).then_some([from, to])
}

/// The outlines of `text` from the origin along +x, `width` wide; a letter
/// the font lacks is a question mark.
fn letters(text: &str, height: f64, width: f64) -> Vec<Vec<DVec2>> {
    let set = |text: &str| text_outline::line(OWN_FONT, text, height, 0.0);
    let made = set(text).or_else(|_| {
        let known = |c: char| set(c.encode_utf8(&mut [0; 4])).is_ok();
        let text: String = text
            .chars()
            .map(|c| if known(c) { c } else { '?' })
            .collect();
        set(&text)
    });
    let Ok(made) = made else {
        return Vec::new();
    };
    let wide = if made.width > 0.0 {
        width / made.width
    } else {
        1.0
    };
    let points = |c: &kangal_core::sketch::SketchEntity| c.polyline();
    made.outlines
        .iter()
        .map(|o| o.iter().flat_map(points).collect::<Vec<DVec2>>())
        .map(|l| l.into_iter().map(|p| DVec2::new(p.x * wide, p.y)).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_core::kernel::draw2d::LineType;

    fn paper() -> Paper {
        Paper {
            size: [100, 50],
            rgb: vec![255; 100 * 50 * 3],
            scale: 1.0,
            top: 50.0,
        }
    }

    fn dark(p: &Paper, x: usize, y: usize) -> bool {
        p.rgb[(y * p.size[0] + x) * 3] < 128
    }

    #[test]
    fn lines_have_their_width_and_gaps_and_stand_upright() {
        let mut p = paper();
        let mut pen = Pen {
            width: 4.0,
            ..Pen::default()
        };
        p.draw(
            &Prim::Line {
                a: DVec2::new(10.0, 40.0),
                b: DVec2::new(90.0, 40.0),
            },
            &pen,
        );
        // 40 mm above the lower edge is 10 below the upper one.
        assert!(dark(&p, 50, 8) && dark(&p, 50, 11));
        assert!(!dark(&p, 50, 7) && !dark(&p, 50, 12) && !dark(&p, 50, 40));
        let mut p = paper();
        (pen.line, pen.width) = (LineType::Dashed, 2.0);
        p.draw(
            &Prim::Line {
                a: DVec2::new(0.0, 25.0),
                b: DVec2::new(100.0, 25.0),
            },
            &pen,
        );
        // Dashes of 24, gaps of 6.
        assert!(dark(&p, 20, 25) && !dark(&p, 27, 25) && dark(&p, 40, 25));
    }

    /// A view point far away, a file from elsewhere: the picture is made all
    /// the same, and the dashes on the paper keep their places.
    #[test]
    fn lines_that_lead_far_off_the_paper_are_drawn_where_they_cross_it() {
        let pen = Pen {
            width: 2.0,
            line: LineType::Dashed,
            ..Pen::default()
        };
        // The pattern of 30 begins far to the left, a whole number of times.
        let mut p = paper();
        let [a, b] = [-3e9, 3e9].map(|x| DVec2::new(x, 25.0));
        p.draw(&Prim::Line { a, b }, &pen);
        assert!(dark(&p, 20, 25) && !dark(&p, 27, 25) && dark(&p, 40, 25));
        for far in [1e17, 1e300, f64::MAX, f64::INFINITY, f64::NAN] {
            let mut p = paper();
            let points = [-far, far].map(|x| DVec2::new(x, 25.0)).to_vec();
            let closed = true;
            p.draw(&Prim::Polyline { points, closed }, &pen);
            let circle = Prim::Circle {
                center: DVec2::splat(far),
                radius: far,
            };
            p.draw(&circle, &pen);
        }
    }

    #[test]
    fn a_sheet_without_a_size_to_draw_is_refused() {
        let mut sheet = sheet2d::sample_sheet();
        for size in [0.0, -1.0, f64::from_bits(1), f64::INFINITY, f64::NAN] {
            sheet.size = DVec2::splat(size);
            assert!(png(&sheet, 64).is_err(), "{size}");
        }
    }

    #[test]
    fn an_area_keeps_its_hole_and_a_text_its_place() {
        let square = |lo: f64, hi: f64| {
            let corners = [(lo, lo), (hi, lo), (hi, hi), (lo, hi)];
            corners.map(|(x, y)| DVec2::new(x, y)).to_vec()
        };
        let mut p = paper();
        let area = Prim::Area {
            loops: vec![square(10.0, 40.0), square(20.0, 30.0)],
            pattern: None,
        };
        p.draw(&area, &Pen::default());
        assert!(dark(&p, 15, 25) && !dark(&p, 25, 25) && dark(&p, 35, 25));
        let mut p = paper();
        let text = Prim::Text {
            at: DVec2::new(10.0, 10.0),
            height: 20.0,
            angle: 0.0,
            anchor: Default::default(),
            text: "H".into(),
        };
        p.draw(&text, &Pen::default());
        let rows: Vec<usize> = (0..50)
            .filter(|y| (0..100).any(|x| dark(&p, x, *y)))
            .collect();
        assert_eq!((rows.first(), rows.last()), (Some(&20), Some(&39)));
    }

    #[test]
    fn a_whole_sheet_is_a_png_of_its_shape() {
        let png = png(&sheet2d::sample_sheet(), 297).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        let side = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!((side(16), side(20)), (297, 210));
    }
}
