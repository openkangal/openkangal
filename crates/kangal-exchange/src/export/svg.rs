// SPDX-License-Identifier: AGPL-3.0-or-later
//! A drawing sheet as SVG 1.1, 1 mm to 1 mm (docs/design/drawing-views.md):
//! for documents, web pages and vector editors. Line types and hatch lines
//! are those of the PDF ([`super::sheet2d`]); text stays text, held to the
//! width the sheet gives it.

use super::sheet2d;
use super::threemf::escape;
use glam::DVec2;
use kangal_kernel::draw2d::{Pen, Prim, Sheet, Stroke};
use std::f64::consts::PI;
use std::fmt::Write as _;

/// The SVG of `sheet`.
pub fn write(sheet: &Sheet) -> String {
    let (w, h) = (n(sheet.size.x), n(sheet.size.y));
    let mut out = String::new();
    // Writing into a string cannot fail.
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}">"#
    );
    let _ = writeln!(out, r##"<rect width="{w}" height="{h}" fill="#ffffff"/>"##);
    for s in &sheet.strokes {
        stroke(&mut out, s, sheet.size.y);
    }
    out.push_str("</svg>\n");
    out
}

/// A length to a ten-thousandth of a millimetre, without idle zeros.
fn n(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0" } else { s }.to_owned()
}

fn colour(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// How a line is drawn with `pen`.
fn line_style(pen: &Pen) -> String {
    let dashes = sheet2d::dash_pattern(pen.line, pen.width);
    let mut out = format!(
        r#"fill="none" stroke="{}" stroke-width="{}""#,
        colour(pen.color),
        n(pen.width)
    );
    if !dashes.is_empty() {
        let d: Vec<String> = dashes.into_iter().map(n).collect();
        let _ = write!(out, r#" stroke-dasharray="{}""#, d.join(" "));
    }
    out
}

/// `M x y L x y ...` through `points`, y turned down from `top`.
fn path(points: &[DVec2], closed: bool, top: f64) -> String {
    let mut out = String::new();
    for (i, p) in points.iter().enumerate() {
        let command = if i == 0 { 'M' } else { 'L' };
        let _ = write!(out, "{command}{} {}", n(p.x), n(top - p.y));
    }
    if closed {
        out.push('Z');
    }
    out
}

fn stroke(out: &mut String, s: &Stroke, top: f64) {
    let line = |out: &mut String, d: &str| {
        let _ = writeln!(out, r#"<path d="{d}" {}/>"#, line_style(&s.pen));
    };
    match &s.prim {
        Prim::Line { a, b } => line(out, &path(&[*a, *b], false, top)),
        Prim::Polyline { points, closed } => line(out, &path(points, *closed, top)),
        Prim::Circle { center, radius } => {
            let _ = writeln!(
                out,
                r#"<circle cx="{}" cy="{}" r="{}" {}/>"#,
                n(center.x),
                n(top - center.y),
                n(*radius),
                line_style(&s.pen)
            );
        }
        Prim::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let sweep = sheet2d::sweep(*start, *end);
            // In two halves, so that a whole turn is drawn too.
            let half = sheet2d::arc_points(*center, *radius, *start, sweep, 2);
            let mut d = path(&half[..1], false, top);
            let r = n(*radius);
            let large = i32::from(sweep / 2.0 > PI);
            for p in &half[1..] {
                let _ = write!(d, "A{r} {r} 0 {large} 0 {} {}", n(p.x), n(top - p.y));
            }
            line(out, &d);
        }
        Prim::Area { loops, pattern } => match pattern {
            Some((angle, spacing)) => {
                let lines = sheet2d::hatch_lines(loops, *angle, *spacing);
                let d: String = lines
                    .iter()
                    .map(|(a, b)| path(&[*a, *b], false, top))
                    .collect();
                if !d.is_empty() {
                    line(out, &d);
                }
            }
            None => {
                let d: String = loops.iter().map(|l| path(l, true, top)).collect();
                let fill = colour(s.pen.color);
                let _ = writeln!(out, r#"<path d="{d}" fill="{fill}" fill-rule="evenodd"/>"#);
            }
        },
        Prim::Text {
            at,
            height,
            angle,
            anchor,
            text,
        } => {
            if text.is_empty() {
                return;
            }
            let width = sheet2d::text_width(text, *height);
            let o = sheet2d::text_origin(*at, *height, *angle, *anchor, width);
            let (x, y) = (n(o.x), n(top - o.y));
            let mut turn = String::new();
            if *angle != 0.0 {
                turn = format!(r#" transform="rotate({} {x} {y})""#, n(-angle.to_degrees()));
            }
            let _ = writeln!(
                out,
                r#"<text x="{x}" y="{y}" font-family="Roboto, Helvetica, Arial, sans-serif" font-size="{}" textLength="{}" lengthAdjust="spacingAndGlyphs" fill="{}"{turn}>{}</text>"#,
                n(height / sheet2d::CAP_HEIGHT),
                n(width),
                colour(s.pen.color),
                escape(text)
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::draw2d::{Anchor, LineType};

    #[test]
    fn every_kind_of_stroke_is_written_upside_down() {
        let mut sheet = sheet2d::sample_sheet();
        let whole = Prim::Arc {
            center: DVec2::new(50.0, 60.0),
            radius: 10.0,
            start: 0.0,
            end: 0.0,
        };
        let turned = Prim::Text {
            at: DVec2::new(20.0, 30.0),
            height: 3.5,
            angle: PI / 2.0,
            anchor: Anchor::BottomLeft,
            text: "Ø40 <A> & B".into(),
        };
        for prim in [whole, turned] {
            sheet.strokes.push(Stroke {
                prim,
                pen: Pen::default(),
            });
        }
        let svg = write(&sheet);
        let top = sheet.size.y;
        assert!(svg.contains(r#"width="297mm" height="210mm""#));
        // A whole turn is two half circles; y runs down from the top.
        let y = n(top - 60.0);
        let arc = format!("M60 {y}A10 10 0 0 0 40 {y}A10 10 0 0 0 60 {y}");
        assert!(svg.contains(&arc), "{arc}");
        assert!(svg.contains("Ø40 &lt;A&gt; &amp; B</text>"));
        assert!(svg.contains(&format!("rotate(-90 20 {})", n(top - 30.0))));
        // One element per stroke, the paper and the sheet's own tags aside.
        let elements = svg.lines().count() - 3;
        assert_eq!(elements, sheet.strokes.len());
        let dashed = sheet.strokes.iter().filter(|s| {
            s.pen.line != LineType::Continuous
                && !matches!(s.prim, Prim::Text { .. } | Prim::Area { pattern: None, .. })
        });
        assert_eq!(svg.matches("stroke-dasharray").count(), dashed.count());
    }
}
