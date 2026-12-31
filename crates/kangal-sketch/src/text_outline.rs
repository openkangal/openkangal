// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outlines of a line of text, read from a font file as sketch curves
//! (docs/design/sketch-text.md): lines, and quadratic or cubic pieces as
//! splines by control points, which are those curves exactly.

use crate::sketch::SketchEntity;
use glam::DVec2;
use kangal_kernel::spline_shape::{SplineForm, SplineShape};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};

/// The font the program ships (assets/fonts/README.md of kangal-app).
pub const OWN_FONT: &[u8] = include_bytes!("../../kangal-app/assets/fonts/Roboto-Regular.ttf");

/// One closed outline: its curves, each beginning where the one before ends.
pub type Outline = Vec<SketchEntity>;

/// Collects the curves of the glyphs, in mm.
struct Pen {
    scale: f64,
    /// Where the glyph being drawn stands.
    offset: f64,
    first: DVec2,
    at: DVec2,
    now: Outline,
    done: Vec<Outline>,
}

impl Pen {
    fn point(&self, x: f32, y: f32) -> DVec2 {
        DVec2::new(
            f64::from(x) * self.scale + self.offset,
            f64::from(y) * self.scale,
        )
    }

    fn line(&mut self, to: DVec2) {
        if to != self.at {
            self.now.push(SketchEntity::Line { a: self.at, b: to });
            self.at = to;
        }
    }

    fn curve(&mut self, points: Vec<DVec2>) {
        let Some(end) = points.last().copied() else {
            return;
        };
        let degree = points.len() as u32 - 1;
        self.now.push(SketchEntity::Spline {
            points,
            closed: false,
            start_tangent: None,
            end_tangent: None,
            shape: SplineShape {
                form: SplineForm::Control { degree },
                ..Default::default()
            },
        });
        self.at = end;
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.first = self.point(x, y);
        self.at = self.first;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.line(self.point(x, y));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.curve(vec![self.at, self.point(cx, cy), self.point(x, y)]);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let points = vec![
            self.at,
            self.point(cx0, cy0),
            self.point(cx1, cy1),
            self.point(x, y),
        ];
        self.curve(points);
    }

    fn close(&mut self) {
        self.line(self.first);
        if !self.now.is_empty() {
            self.done.push(std::mem::take(&mut self.now));
        }
    }
}

/// A line of text set in a font.
#[derive(Debug, Default)]
pub struct Line {
    pub outlines: Vec<Outline>,
    /// From the start of the first letter to the end of the last.
    pub width: f64,
}

/// `text` from the origin along +x, its capitals `height` tall, the letters
/// `spacing` further apart than the font has them. Refused: a file that is no
/// font, and a character the font does not have.
pub fn line(font: &[u8], text: &str, height: f64, spacing: f64) -> Result<Line, &'static str> {
    let font = FontRef::from_index(font, 0).map_err(|_| "err_text_font")?;
    let whole = LocationRef::default();
    let size = Size::unscaled();
    let metrics = font.metrics(size, whole);
    // Fonts without the entry: seven tenths of the em is the usual height.
    let capital = metrics
        .cap_height
        .filter(|h| *h > 0.0)
        .map_or(0.7 * f64::from(metrics.units_per_em), f64::from);
    let (map, advances) = (font.charmap(), font.glyph_metrics(size, whole));
    let glyphs = font.outline_glyphs();
    let mut pen = Pen {
        scale: height / capital,
        offset: 0.0,
        first: DVec2::ZERO,
        at: DVec2::ZERO,
        now: Vec::new(),
        done: Vec::new(),
    };
    let mut width = 0.0;
    for c in text.chars() {
        let id = map.map(c).ok_or("err_text_letter")?;
        pen.first = DVec2::new(pen.offset, 0.0);
        pen.at = pen.first;
        if let Some(glyph) = glyphs.get(id) {
            glyph
                .draw(DrawSettings::unhinted(size, whole), &mut pen)
                .map_err(|_| "err_text_font")?;
            pen.close();
        }
        let step = f64::from(advances.advance_width(id).unwrap_or(0.0)) * pen.scale;
        width = pen.offset + step;
        pen.offset = width + spacing;
    }
    Ok(Line {
        outlines: pen.done,
        width,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom2;

    fn ends(c: &SketchEntity) -> (DVec2, DVec2) {
        geom2::ends(c).expect("an open curve")
    }

    #[test]
    fn letters_give_closed_outlines_of_the_height_asked_for() {
        let made = line(OWN_FONT, "HOI", 10.0, 0.0).unwrap();
        // H and I have one outline each, O has two.
        assert_eq!(made.outlines.len(), 4);
        for outline in &made.outlines {
            for (k, c) in outline.iter().enumerate() {
                let next = &outline[(k + 1) % outline.len()];
                assert!(ends(c).1.distance(ends(next).0) < 1e-12);
            }
        }
        let h = &made.outlines[0];
        assert_eq!(h.len(), 12, "straight strokes only");
        let top = h.iter().map(|c| ends(c).0.y).fold(f64::MIN, f64::max);
        assert!((top - 10.0).abs() < 1e-9, "{top}");
        assert!(made.width > 15.0 && made.width < 30.0, "{}", made.width);
    }

    /// The hook of such a letter lies over the letter: one piece to cut.
    #[test]
    fn letters_with_a_cedilla_are_one_area() {
        use kangal_kernel::profile::{find_loops, regions};
        for c in ['\u{15e}', '\u{15f}', '\u{c7}', '\u{e7}'] {
            let made = line(OWN_FONT, &c.to_string(), 10.0, 0.0).unwrap();
            let curves: Outline = made.outlines.into_iter().flatten().collect();
            let areas = regions(&find_loops(&curves, 1e-6));
            assert_eq!(areas.len(), 1, "{c}");
            let plane = kangal_kernel::geom::Plane::XY;
            let (solid, _) = kangal_kernel::prism::prism(&plane, &areas, 0.0, 1.0);
            assert_eq!(kangal_kernel::check_solid(&solid), Ok(()), "{c}");
        }
    }

    #[test]
    fn spacing_a_missing_letter_and_a_file_that_is_no_font() {
        let near = line(OWN_FONT, "AB", 5.0, 0.0).unwrap().width;
        let wide = line(OWN_FONT, "AB", 5.0, 1.5).unwrap().width;
        assert!((wide - near - 1.5).abs() < 1e-9);
        let space = line(OWN_FONT, "A B", 5.0, 0.0).unwrap();
        assert!(space.width > near && space.outlines.len() == 5);
        // A letter the program's own font does not have.
        let strange = char::from_u32(0x4e2d).unwrap().to_string();
        assert_eq!(
            line(OWN_FONT, &strange, 5.0, 0.0).unwrap_err(),
            "err_text_letter"
        );
        assert_eq!(
            line(b"no font", "A", 5.0, 0.0).unwrap_err(),
            "err_text_font"
        );
    }
}
