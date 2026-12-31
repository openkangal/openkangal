// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drafting symbol geometry (docs/design/drafting.md §7).
//!
//! Pure functions that turn measured points, positions and texts into
//! [`draw2d::Stroke`] lists: dimensions with their arrows, extension lines and
//! tolerances, geometrical tolerance frames and datums, surface texture
//! symbols, balloons, leaders, centre and axis lines, weld symbols, tables and
//! the ISO 7200 title block. Nothing here holds document state; the drawing
//! document with its dimensions and annotations keeps the inputs and calls
//! these to draw.
//!
//! Everything is in sheet millimetres, y up, as `draw2d` has it. Text heights
//! are cap heights, as in `draw2d`.

pub mod annotation;
pub mod arrow;
pub mod dimension;
pub mod fold;
pub mod gdt;
pub mod hole_signs;
pub use kangal_standard::iso286;
pub mod roughness;
pub mod slope;
pub mod table;
pub mod tolerance;

use glam::DVec2;
use kangal_base::unit_system::UnitSystem;
use kangal_exchange::export::sheet2d::text_width;
use kangal_kernel::draw2d::{Anchor, LineType, Pen, Prim, Stroke};

pub use arrow::ArrowKind;

/// Sizes and pens shared by every symbol. [`Style::default`] is the common
/// ISO drafting standard of large CAD programs where it states the value, ISO 129-1 and ISO 3098
/// otherwise (see the design note for the source of each).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Cap height of dimension and annotation text (3.5).
    pub text_height: f64,
    /// Tolerance and secondary text height as a share of `text_height`
    /// (0.7, one ISO 3098 size down: 3.5 gives 2.5).
    pub tolerance_ratio: f64,
    /// Length of an arrow head along its shaft (2.0).
    pub arrow_length: f64,
    /// Included angle of an arrow head, radians (30°).
    pub arrow_angle: f64,
    /// Length of an oblique stroke terminator (3.0).
    pub oblique_length: f64,
    /// Diameter of a dot terminator (1.0).
    pub dot_diameter: f64,
    /// Gap between the feature and the start of an extension line (2.0).
    pub extension_gap: f64,
    /// How far an extension line runs past the dimension line (2.0).
    pub extension_overshoot: f64,
    /// How far a dimension line runs past arrows turned outside (5.0).
    pub flipped_overrun: f64,
    /// Space between a dimension line and the bottom of its text (1.0).
    pub text_offset: f64,
    /// Clearance kept around text and inside frames (0.5).
    pub text_gap: f64,
    /// How far centre and axis lines run past the outline (3.0).
    pub axis_overshoot: f64,
    /// From one line of a note to the next, in text heights (1.6).
    pub line_spacing: f64,
    /// What one millimetre of paper is in the plane drawn in (1; in a view
    /// one over its scale).
    pub paper: f64,
    /// Thin pen of dimension, leader and extension lines.
    pub thin: Pen,
    /// Pen of centre and axis lines.
    pub chain: Pen,
    /// Pen of frames and the outer border of tables.
    pub frame: Pen,
    /// Decimal sign of written values.
    pub decimal: char,
    /// Rounding step of written lengths (0.01).
    pub precision: f64,
    /// Rounding step of written angles in degrees (0.01).
    pub angle_precision: f64,
    /// Trailing zeros are written up to the rounding step (25.00).
    pub keep_zeros: bool,
    /// The units lengths are written in: millimetres are measured, and
    /// `precision` is a step of this unit.
    pub units: UnitSystem,
    /// Lengths are written in inches too, with this many decimals, where they
    /// do not say otherwise.
    pub second: Option<u8>,
    /// The arrow of the dimensions that say none of their own.
    pub arrow: Option<ArrowKind>,
}

impl Default for Style {
    fn default() -> Self {
        let thin = Pen {
            line: LineType::Continuous,
            width: 0.25,
            color: [0, 0, 0],
        };
        Style {
            text_height: 3.5,
            tolerance_ratio: 0.7,
            arrow_length: 2.0,
            arrow_angle: 30f64.to_radians(),
            oblique_length: 3.0,
            dot_diameter: 1.0,
            extension_gap: 2.0,
            extension_overshoot: 2.0,
            flipped_overrun: 5.0,
            text_offset: 1.0,
            text_gap: 0.5,
            axis_overshoot: 3.0,
            line_spacing: 1.6,
            paper: 1.0,
            thin,
            chain: Pen {
                line: LineType::Chain,
                width: 0.18,
                ..thin
            },
            frame: Pen {
                width: 0.35,
                ..thin
            },
            decimal: '.',
            precision: 0.01,
            angle_precision: 0.01,
            keep_zeros: false,
            units: UnitSystem::Mm,
            second: None,
            arrow: None,
        }
    }
}

impl Style {
    /// Cap height of tolerance and other secondary text.
    pub fn small_height(&self) -> f64 {
        self.text_height * self.tolerance_ratio
    }

    /// The style in a plane where one millimetre of paper is `k`: what is
    /// drawn there has its paper size once it is placed.
    pub fn shrunk(self, k: f64) -> Style {
        Style {
            text_height: self.text_height * k,
            arrow_length: self.arrow_length * k,
            oblique_length: self.oblique_length * k,
            dot_diameter: self.dot_diameter * k,
            extension_gap: self.extension_gap * k,
            extension_overshoot: self.extension_overshoot * k,
            flipped_overrun: self.flipped_overrun * k,
            text_offset: self.text_offset * k,
            text_gap: self.text_gap * k,
            axis_overshoot: self.axis_overshoot * k,
            paper: self.paper * k,
            ..self
        }
    }

    /// `value` rounded to `step` and written with the style's decimal sign,
    /// trailing zeros dropped ("25", "12.5", "0.02") unless `keep_zeros`.
    pub fn number(&self, value: f64, step: f64) -> String {
        if self.keep_zeros && step > 0.0 {
            let v = (value / step).round() * step;
            // Negative zero is written without its sign.
            let v = if v == 0.0 { 0.0 } else { v };
            let s = format!("{v:.places$}", places = decimals_of(step));
            return s.replace('.', &self.decimal.to_string());
        }
        format_number(value, step, self.decimal)
    }

    /// The style of a drawing that keeps `units`; none: millimetres.
    pub fn written_in(self, units: Option<UnitSystem>) -> Style {
        let units = units.unwrap_or(UnitSystem::Mm);
        Style {
            units,
            precision: match units {
                UnitSystem::Mm => 0.01,
                UnitSystem::M => 0.0001,
                _ => 0.001,
            },
            ..self
        }
    }

    /// A length of `value` mm as written on a dimension.
    pub fn length(&self, value: f64) -> String {
        self.in_unit(value / self.units.length(), self.precision)
    }

    /// A length that is in the units of the style already, rounded to
    /// `step`: feet and inches as `1' 3.5"`.
    pub fn in_unit(&self, value: f64, step: f64) -> String {
        if self.units != UnitSystem::FootInch {
            return self.number(value, step);
        }
        let whole = match step > 0.0 {
            true => (value.abs() / step).round() * step,
            false => value.abs(),
        };
        // 11.9999999 is twelve: a foot.
        let feet = ((whole + 1e-9) / 12.0).floor();
        let inches = self.number((whole - 12.0 * feet).max(0.0), step);
        let sign = if value < 0.0 && whole > 0.0 { "-" } else { "" };
        match feet > 0.0 {
            true => format!("{sign}{feet}' {inches}\""),
            false => format!("{sign}{inches}\""),
        }
    }
}

/// `value` rounded to `step` (none when `step <= 0`), trailing zeros
/// dropped, written with `decimal`. Negative zero is written "0".
pub fn format_number(value: f64, step: f64, decimal: char) -> String {
    let (v, places) = if step > 0.0 {
        let places = decimals_of(step);
        ((value / step).round() * step, places)
    } else {
        (value, 6)
    };
    let mut s = format!("{v:.places$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".into();
    }
    if decimal != '.' {
        s = s.replace('.', &decimal.to_string());
    }
    s
}

/// The number of decimals a rounding step needs (0.01 gives 2, 0.5 gives 1).
fn decimals_of(step: f64) -> usize {
    let mut places = 0;
    let mut s = step;
    while places < 9 && (s - s.round()).abs() > 1e-9 {
        s *= 10.0;
        places += 1;
    }
    places
}

/// The left normal of a direction.
pub fn perp(d: DVec2) -> DVec2 {
    DVec2::new(-d.y, d.x)
}

/// `dir` normalised, or +x when it has no length.
pub fn unit(dir: DVec2) -> DVec2 {
    dir.try_normalize().unwrap_or(DVec2::X)
}

/// The text angle for a line along `dir` read the ISO way: from the bottom
/// or from the right of the sheet, never upside down. The result lies in
/// (-90°, 90°].
pub fn readable_angle(dir: DVec2) -> f64 {
    let mut a = dir.y.atan2(dir.x);
    let half = std::f64::consts::FRAC_PI_2;
    if a > half + 1e-9 {
        a -= std::f64::consts::PI;
    } else if a <= -half + 1e-9 {
        a += std::f64::consts::PI;
    }
    a
}

pub fn line(a: DVec2, b: DVec2, pen: Pen) -> Stroke {
    Stroke {
        prim: Prim::Line { a, b },
        pen,
    }
}

pub fn circle(center: DVec2, radius: f64, pen: Pen) -> Stroke {
    Stroke {
        prim: Prim::Circle { center, radius },
        pen,
    }
}

pub fn polyline(points: Vec<DVec2>, closed: bool, pen: Pen) -> Stroke {
    Stroke {
        prim: Prim::Polyline { points, closed },
        pen,
    }
}

pub fn fill(points: Vec<DVec2>, pen: Pen) -> Stroke {
    Stroke {
        prim: Prim::Area {
            loops: vec![points],
            pattern: None,
        },
        pen,
    }
}

pub fn text(at: DVec2, height: f64, angle: f64, anchor: Anchor, s: &str, pen: Pen) -> Stroke {
    Stroke {
        prim: Prim::Text {
            at,
            height,
            angle,
            anchor,
            text: s.to_string(),
        },
        pen,
    }
}

/// A few text runs laid out in a local frame: x along the baseline, y up,
/// origin at the start of the main baseline. Dimension values with their
/// tolerances are built as one block, measured, then placed and turned.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextBlock {
    /// Each run: baseline start in the local frame, cap height, text.
    pub runs: Vec<(DVec2, f64, String)>,
    /// Frames drawn round runs (an exact dimension): their corners.
    pub boxes: Vec<(DVec2, DVec2)>,
    /// Drawn symbols, as open lines through their points.
    pub lines: Vec<Vec<DVec2>>,
    /// A text centred under the block, below the line the block stands on
    /// (not part of its extent): its baseline, cap height and what it says.
    pub under: Option<(f64, f64, String)>,
}

impl TextBlock {
    /// One run of `height` at the origin.
    pub fn single(s: &str, height: f64) -> TextBlock {
        TextBlock {
            runs: vec![(DVec2::ZERO, height, s.to_string())],
            ..TextBlock::default()
        }
    }

    /// The block's extent: (min, max) corners over every run's box.
    pub fn bounds(&self) -> (DVec2, DVec2) {
        let mut lo = DVec2::splat(f64::INFINITY);
        let mut hi = DVec2::splat(f64::NEG_INFINITY);
        for (at, h, s) in &self.runs {
            let w = text_width(s, *h);
            lo = lo.min(*at);
            hi = hi.max(*at + DVec2::new(w, *h));
        }
        for (a, b) in &self.boxes {
            lo = lo.min(*a);
            hi = hi.max(*b);
        }
        for p in self.lines.iter().flatten() {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        if self.runs.is_empty() && self.lines.is_empty() {
            (DVec2::ZERO, DVec2::ZERO)
        } else {
            (lo, hi)
        }
    }

    pub fn width(&self) -> f64 {
        let (lo, hi) = self.bounds();
        hi.x - lo.x
    }

    pub fn height(&self) -> f64 {
        let (lo, hi) = self.bounds();
        hi.y - lo.y
    }

    /// Appends `other` to the right of this block, `gap` apart, both on the
    /// same main baseline.
    pub fn append(&mut self, other: TextBlock, gap: f64) {
        let dx = if self.runs.is_empty() && self.lines.is_empty() {
            0.0
        } else {
            self.bounds().1.x + gap
        };
        let lo = other.bounds().0.x;
        for (at, h, s) in other.runs {
            self.runs.push((at + DVec2::new(dx - lo, 0.0), h, s));
        }
        for (a, b) in other.boxes {
            let by = DVec2::new(dx - lo, 0.0);
            self.boxes.push((a + by, b + by));
        }
        for l in other.lines {
            let by = DVec2::new(dx - lo, 0.0);
            self.lines.push(l.into_iter().map(|p| p + by).collect());
        }
    }

    /// A frame round all of it, `gap` clear of the text.
    pub fn boxed(mut self, gap: f64) -> TextBlock {
        let (lo, hi) = self.bounds();
        let g = DVec2::splat(gap);
        self.boxes.push((lo - g, hi + g));
        self
    }

    /// The block drawn with the middle of its bottom edge at `at`, turned by
    /// `angle` about that point.
    pub fn place_bottom_center(&self, at: DVec2, angle: f64, pen: Pen) -> Vec<Stroke> {
        let (lo, hi) = self.bounds();
        let anchor = DVec2::new((lo.x + hi.x) / 2.0, lo.y);
        self.place(at, anchor, angle, pen)
    }

    /// The block drawn so that its local point `anchor` lands on `at`,
    /// turned by `angle`.
    pub fn place(&self, at: DVec2, anchor: DVec2, angle: f64, pen: Pen) -> Vec<Stroke> {
        let r = DVec2::from_angle(angle);
        let to = |p: DVec2| at + r.rotate(p - anchor);
        let frames = self.boxes.iter().map(|(a, b)| {
            let corners = [*a, DVec2::new(b.x, a.y), *b, DVec2::new(a.x, b.y)];
            polyline(corners.map(to).to_vec(), true, pen)
        });
        let lines = self
            .lines
            .iter()
            .map(|l| polyline(l.iter().copied().map(to).collect(), false, pen));
        let under = self.under.iter().map(|(y, h, s)| {
            let (lo, hi) = self.bounds();
            let x = (lo.x + hi.x - text_width(s, *h)) / 2.0;
            let start = to(DVec2::new(x, *y));
            text(start, *h, angle, Anchor::BottomLeft, s, pen)
        });
        self.runs
            .iter()
            .filter(|(_, _, s)| !s.is_empty())
            .map(|(p, h, s)| {
                text(
                    at + r.rotate(*p - anchor),
                    *h,
                    angle,
                    Anchor::BottomLeft,
                    s,
                    pen,
                )
            })
            .chain(frames)
            .chain(lines)
            .chain(under)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_drop_trailing_zeros_and_round() {
        assert_eq!(format_number(25.0, 0.01, '.'), "25");
        assert_eq!(format_number(12.504, 0.01, '.'), "12.5");
        assert_eq!(format_number(0.0249, 0.01, ','), "0,02");
        assert_eq!(format_number(-0.001, 0.01, '.'), "0");
        assert_eq!(format_number(7.25, 0.5, '.'), "7.5");
    }

    #[test]
    fn readable_angle_never_upside_down() {
        use std::f64::consts::{FRAC_PI_2, PI};
        assert!((readable_angle(DVec2::new(-1.0, 0.0))).abs() < 1e-12);
        assert!((readable_angle(DVec2::new(0.0, -1.0)) - FRAC_PI_2).abs() < 1e-12);
        assert!((readable_angle(DVec2::new(0.0, 1.0)) - FRAC_PI_2).abs() < 1e-12);
        let a = readable_angle(DVec2::new(-1.0, -1.0));
        assert!((a - PI / 4.0).abs() < 1e-12);
    }

    #[test]
    fn blocks_append_side_by_side() {
        let mut b = TextBlock::single("25", 3.5);
        let w = b.width();
        b.append(TextBlock::single("H7", 3.5), 1.0);
        assert!((b.runs[1].0.x - (w + 1.0)).abs() < 1e-9);
        let strokes = b.place_bottom_center(DVec2::new(10.0, 0.0), 0.0, Pen::default());
        assert_eq!(strokes.len(), 2);
    }

    #[test]
    fn default_style_follows_the_iso_standard() {
        let s = Style::default();
        assert_eq!(s.text_height, 3.5);
        assert_eq!(s.extension_gap, 2.0);
        assert_eq!(s.extension_overshoot, 2.0);
        assert_eq!(s.length(10.004), "10");
    }
}
