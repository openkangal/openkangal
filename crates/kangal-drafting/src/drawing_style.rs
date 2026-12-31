// SPDX-License-Identifier: AGPL-3.0-or-later
//! The style of a drawing (docs/design/drawing-sheets.md, "Lines and
//! letters"): one set of line widths and letter heights for all its sheets, by
//! the size of the paper or as typed. A drawing without one is drawn as before
//! there were styles.

use crate::drafting_symbols::Style;
use crate::drawing::{DrawingSheet, Paper};
use crate::drawing_dim::Spacing;
use crate::drawing_pens as pens;
use kangal_kernel::draw2d::Pen;
use serde::{Deserialize, Serialize};

/// The line widths to choose from, mm: each about the root of 2 of the last.
pub const WIDTHS: [f64; 7] = [0.13, 0.18, 0.25, 0.35, 0.5, 0.7, 1.0];
/// The letter heights to choose from, mm.
pub const HEIGHTS: [f64; 6] = [2.5, 3.5, 5.0, 7.0, 10.0, 14.0];
/// From one line of a note to the next, in letter heights.
const LINES: f64 = 1.4;
/// The letters everything else is measured by.
const USUAL: f64 = 3.5;

/// Widths and heights on paper, mm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawingStyle {
    /// Visible edges; all other lines but the frame are half as wide.
    pub thick: f64,
    /// The capital letters of notes, lists and names of views.
    pub letters: f64,
    /// Those of dimensions and tolerances; absent: `letters`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimensions: Option<f64>,
    /// The length of an arrow head; absent: the letters of dimensions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrow: Option<f64>,
}

impl DrawingStyle {
    /// The set for a sheet: large paper is read from further away.
    pub fn by_paper(sheet: &DrawingSheet) -> DrawingStyle {
        let long = sheet.size().max_element();
        // A paper of another size counts as the format it is nearest to.
        let large = long > (Paper::A1.landscape().x + Paper::A2.landscape().x) / 2.0;
        let (thick, letters) = if large { (0.7, 5.0) } else { (0.5, 3.5) };
        DrawingStyle {
            thick,
            letters,
            dimensions: None,
            arrow: None,
        }
    }

    /// Can it be drawn with?
    pub fn is_valid(&self) -> bool {
        let height = |h: f64| (1.0..=50.0).contains(&h);
        (0.05..=5.0).contains(&self.thick)
            && height(self.letters)
            && self.dimensions.is_none_or(height)
            && self.arrow.is_none_or(height)
    }

    fn thin(&self) -> f64 {
        self.thick / 2.0
    }

    /// Symbols and texts with letters of `height`.
    fn with(&self, height: f64) -> Style {
        let s = Style::default();
        let k = height / USUAL;
        let pen = |p: Pen, width: f64| Pen { width, ..p };
        Style {
            text_height: height,
            arrow_length: self.arrow.unwrap_or(height),
            oblique_length: s.oblique_length * k,
            dot_diameter: s.dot_diameter * k,
            extension_gap: s.extension_gap * k,
            extension_overshoot: s.extension_overshoot * k,
            flipped_overrun: s.flipped_overrun * k,
            text_offset: s.text_offset * k,
            text_gap: s.text_gap * k,
            axis_overshoot: s.axis_overshoot * k,
            line_spacing: LINES,
            thin: pen(s.thin, self.thin()),
            chain: pen(s.chain, self.thin()),
            frame: pen(s.frame, self.thick),
            ..s
        }
    }
}

/// How notes, lists and tables are drawn on paper.
pub fn notes(style: Option<&DrawingStyle>) -> Style {
    style.map_or_else(Style::default, |s| s.with(s.letters))
}

/// How dimensions and tolerances are drawn on paper.
pub fn dimensions(style: Option<&DrawingStyle>) -> Style {
    style.map_or_else(Style::default, |s| {
        s.with(s.dimensions.unwrap_or(s.letters))
    })
}

/// How much larger than usual the letters are that have no height of their
/// own: names of views, letters of sections.
pub fn enlarged(style: Option<&DrawingStyle>) -> f64 {
    style.map_or(1.0, |s| s.letters / USUAL)
}

/// Where dimensions go that nobody placed by hand: the first row three
/// letters off, the next two letters after each other. Without a style
/// `usual`.
pub fn spacing(style: Option<&DrawingStyle>, usual: Spacing) -> Spacing {
    style.map_or(usual, |s| {
        let h = s.dimensions.unwrap_or(s.letters);
        Spacing {
            offset: 3.0 * h,
            between: 2.0 * h,
        }
    })
}

/// The pens a sheet is drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pens {
    pub frame: Pen,
    pub visible: Pen,
    pub hidden: Pen,
    pub axis: Pen,
    pub thin: Pen,
}

impl Default for Pens {
    fn default() -> Self {
        Pens {
            frame: pens::frame_pen(),
            visible: pens::visible_pen(),
            hidden: pens::hidden_pen(),
            axis: pens::axis_pen(),
            thin: pens::thin_pen(),
        }
    }
}

impl Pens {
    pub fn of(style: Option<&DrawingStyle>) -> Pens {
        let usual = Pens::default();
        let Some(s) = style else {
            return usual;
        };
        let pen = |p: Pen, width: f64| Pen { width, ..p };
        Pens {
            frame: usual.frame,
            visible: pen(usual.visible, s.thick),
            hidden: pen(usual.hidden, s.thin()),
            axis: pen(usual.axis, s.thin()),
            thin: pen(usual.thin, s.thin()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::Orientation;

    fn sheet(paper: Paper) -> DrawingSheet {
        let mut out = DrawingSheet::new(1, "S".into());
        out.paper = paper;
        out
    }

    #[test]
    fn large_paper_gets_wider_lines_and_larger_letters() {
        let a0 = DrawingStyle::by_paper(&sheet(Paper::A0));
        let pens = Pens::of(Some(&a0));
        assert_eq!((pens.visible.width, pens.hidden.width), (0.7, 0.35));
        assert_eq!(pens.thin.width, 0.35);
        assert_eq!(notes(Some(&a0)).text_height, 5.0);
        let rows = spacing(Some(&a0), Spacing::default());
        assert_eq!((rows.offset, rows.between), (15.0, 10.0));
        let mut small = sheet(Paper::A4);
        small.orientation = Orientation::Portrait;
        let a4 = DrawingStyle::by_paper(&small);
        let pens = Pens::of(Some(&a4));
        assert_eq!((pens.visible.width, pens.thin.width), (0.5, 0.25));
        assert_eq!(dimensions(Some(&a4)).text_height, 3.5);
        assert_eq!(spacing(Some(&a4), Spacing::default()).between, 7.0);
        assert_eq!(DrawingStyle::by_paper(&sheet(Paper::A1)).thick, 0.7);
        assert_eq!(DrawingStyle::by_paper(&sheet(Paper::A2)).thick, 0.5);
    }

    #[test]
    fn a_drawing_without_a_style_is_drawn_as_before() {
        assert_eq!(notes(None), Style::default());
        assert_eq!(Pens::of(None), Pens::default());
        assert_eq!(spacing(None, Spacing::default()), Spacing::default());
        assert_eq!(enlarged(None), 1.0);
    }

    #[test]
    fn a_dimension_may_have_letters_of_its_own() {
        let s = DrawingStyle {
            dimensions: Some(3.5),
            arrow: Some(3.0),
            ..DrawingStyle::by_paper(&sheet(Paper::A0))
        };
        assert!(s.is_valid());
        assert_eq!(dimensions(Some(&s)).text_height, 3.5);
        assert_eq!(dimensions(Some(&s)).arrow_length, 3.0);
        assert_eq!(notes(Some(&s)).text_height, 5.0);
        assert!(!DrawingStyle { thick: 0.0, ..s }.is_valid());
    }
}
