// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables (bill of material, revision lists) and the ISO 7200 title block.

use super::{line, polyline, Style};
use glam::DVec2;
use kangal_exchange::export::sheet2d::text_width;
use kangal_kernel::draw2d::{Anchor, Stroke};

/// How a column's texts sit in their cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// Which way rows are added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Growth {
    /// The first row on top, the origin is the upper left corner.
    #[default]
    Down,
    /// The first row at the bottom, the origin is the lower left corner (a
    /// bill of material standing on the title block).
    Up,
}

/// A grid of texts.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Table {
    /// Column widths in millimetres; a missing width is fitted to the
    /// column's widest text.
    pub widths: Vec<Option<f64>>,
    pub align: Vec<Align>,
    /// Row texts; the first row is the header when `header` is set.
    pub rows: Vec<Vec<String>>,
    pub header: bool,
    /// Row height (ISO 7200 suggests multiples of the text height; default
    /// two text heights when zero).
    pub row_height: f64,
    pub growth: Growth,
}

impl Table {
    /// The column widths actually used.
    pub fn column_widths(&self, style: &Style) -> Vec<f64> {
        let h = style.text_height;
        let cols = self
            .rows
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(0)
            .max(self.widths.len());
        (0..cols)
            .map(|c| {
                self.widths.get(c).copied().flatten().unwrap_or_else(|| {
                    self.rows
                        .iter()
                        .filter_map(|r| r.get(c))
                        .map(|t| text_width(t, h))
                        .fold(0.0, f64::max)
                        + 2.0 * h
                })
            })
            .collect()
    }

    pub fn row_height(&self, style: &Style) -> f64 {
        if self.row_height > 0.0 {
            self.row_height
        } else {
            2.0 * style.text_height
        }
    }

    /// The table's (width, height).
    pub fn size(&self, style: &Style) -> DVec2 {
        DVec2::new(
            self.column_widths(style).iter().sum(),
            self.row_height(style) * self.rows.len() as f64,
        )
    }

    /// The table drawn at `origin`: the outer border and the header rule
    /// with the frame pen, the other rules thin.
    pub fn strokes(&self, origin: DVec2, style: &Style) -> Vec<Stroke> {
        let widths = self.column_widths(style);
        let rh = self.row_height(style);
        let size = self.size(style);
        let h = style.text_height;
        // Local y of the bottom of row r.
        let row_bottom = |r: usize| match self.growth {
            Growth::Down => -(r as f64 + 1.0) * rh,
            Growth::Up => r as f64 * rh,
        };
        let (y0, y1) = match self.growth {
            Growth::Down => (-size.y, 0.0),
            Growth::Up => (0.0, size.y),
        };
        let p = |x: f64, y: f64| origin + DVec2::new(x, y);
        let mut out = vec![polyline(
            vec![p(0.0, y0), p(size.x, y0), p(size.x, y1), p(0.0, y1)],
            true,
            style.frame,
        )];
        let mut x = 0.0;
        for w in widths.iter().take(widths.len().saturating_sub(1)) {
            x += w;
            out.push(line(p(x, y0), p(x, y1), style.thin));
        }
        for r in 1..self.rows.len() {
            let y = match self.growth {
                Growth::Down => -(r as f64) * rh,
                Growth::Up => r as f64 * rh,
            };
            let pen = if self.header && r == 1 {
                style.frame
            } else {
                style.thin
            };
            out.push(line(p(0.0, y), p(size.x, y), pen));
        }
        for (r, row) in self.rows.iter().enumerate() {
            let base = row_bottom(r) + (rh - h) / 2.0;
            let mut x = 0.0;
            for (c, text) in row.iter().enumerate() {
                let w = widths.get(c).copied().unwrap_or(0.0);
                if !text.is_empty() {
                    let tw = text_width(text, h);
                    let pad = h / 2.0;
                    let tx = match self.align.get(c).copied().unwrap_or_default() {
                        Align::Left => x + pad,
                        Align::Center => x + (w - tw) / 2.0,
                        Align::Right => x + w - pad - tw,
                    };
                    out.push(super::text(
                        p(tx, base),
                        h,
                        0.0,
                        Anchor::BottomLeft,
                        text,
                        style.thin,
                    ));
                }
                x += w;
            }
        }
        out
    }
}

/// The data fields of an ISO 7200 title block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TitleField {
    LegalOwner,
    IdentificationNumber,
    Revision,
    DateOfIssue,
    Sheet,
    Language,
    Title,
    SupplementaryTitle,
    ResponsibleDepartment,
    TechnicalReference,
    Creator,
    ApprovalPerson,
    DocumentType,
    DocumentStatus,
    Classification,
}

impl TitleField {
    /// The small label printed in the field's corner.
    pub fn label(self) -> &'static str {
        match self {
            TitleField::LegalOwner => "Legal owner",
            TitleField::IdentificationNumber => "Identification number",
            TitleField::Revision => "Rev.",
            TitleField::DateOfIssue => "Date of issue",
            TitleField::Sheet => "Sheet",
            TitleField::Language => "Lang.",
            TitleField::Title => "Title, supplementary title",
            TitleField::SupplementaryTitle => "",
            TitleField::ResponsibleDepartment => "Responsible dept.",
            TitleField::TechnicalReference => "Technical reference",
            TitleField::Creator => "Created by",
            TitleField::ApprovalPerson => "Approved by",
            TitleField::DocumentType => "Document type",
            TitleField::DocumentStatus => "Document status",
            TitleField::Classification => "Classification/key words",
        }
    }
}

/// The title block's width (ISO 7200: at most 180 mm, so it fits A4).
pub const TITLE_BLOCK_WIDTH: f64 = 180.0;
/// The height of one title block row.
pub const TITLE_ROW: f64 = 9.0;

/// Each field's cell in the title block: x, y of its lower left corner from
/// the block's lower left, width, height. The identification fields take the
/// right part, the title the middle, the people and departments the left,
/// as ISO 7200 groups them.
pub fn title_block_cells() -> Vec<(TitleField, [f64; 4])> {
    use TitleField::*;
    let r = TITLE_ROW;
    vec![
        (ResponsibleDepartment, [0.0, 3.0 * r, 40.0, r]),
        (TechnicalReference, [0.0, 2.0 * r, 40.0, r]),
        (Creator, [0.0, r, 40.0, r]),
        (ApprovalPerson, [0.0, 0.0, 40.0, r]),
        (DocumentType, [40.0, 3.0 * r, 40.0, r]),
        (DocumentStatus, [80.0, 3.0 * r, 40.0, r]),
        (Classification, [40.0, 2.0 * r, 80.0, r]),
        (Title, [40.0, r, 80.0, r]),
        (SupplementaryTitle, [40.0, 0.0, 80.0, r]),
        (LegalOwner, [120.0, 2.0 * r, 60.0, 2.0 * r]),
        (IdentificationNumber, [120.0, r, 60.0, r]),
        (Revision, [120.0, 0.0, 15.0, r]),
        (DateOfIssue, [135.0, 0.0, 25.0, r]),
        (Language, [160.0, 0.0, 8.0, r]),
        (Sheet, [168.0, 0.0, 12.0, r]),
    ]
}

/// An ISO 7200 title block with its lower right corner at `lower_right`
/// (the inner corner of the drawing frame). Every field is drawn with its
/// label; `fields` gives the values, and fields not listed stay empty. The
/// title and the identification number are written larger.
pub fn title_block(
    lower_right: DVec2,
    fields: &[(TitleField, String)],
    style: &Style,
) -> Vec<Stroke> {
    let origin = lower_right - DVec2::new(TITLE_BLOCK_WIDTH, 0.0);
    let label_h = 1.8;
    let mut out = vec![polyline(
        vec![
            origin,
            origin + DVec2::new(TITLE_BLOCK_WIDTH, 0.0),
            origin + DVec2::new(TITLE_BLOCK_WIDTH, 4.0 * TITLE_ROW),
            origin + DVec2::new(0.0, 4.0 * TITLE_ROW),
        ],
        true,
        style.frame,
    )];
    for (field, [x, y, w, h]) in title_block_cells() {
        let at = origin + DVec2::new(x, y);
        out.push(polyline(
            vec![
                at,
                at + DVec2::new(w, 0.0),
                at + DVec2::new(w, h),
                at + DVec2::new(0.0, h),
            ],
            true,
            style.thin,
        ));
        let label = field.label();
        if !label.is_empty() {
            out.push(super::text(
                at + DVec2::new(1.0, h - 1.0),
                label_h,
                0.0,
                Anchor::TopLeft,
                label,
                style.thin,
            ));
        }
        let value = fields
            .iter()
            .find(|(f, _)| *f == field)
            .map(|(_, v)| v.as_str())
            .unwrap_or("");
        if !value.is_empty() {
            let big = matches!(field, TitleField::Title | TitleField::IdentificationNumber);
            let mut th = if big { 5.0 } else { style.text_height };
            // Shrink a value that would run out of its cell.
            let avail = w - 2.0;
            let tw = text_width(value, th);
            if tw > avail && tw > 0.0 {
                th *= avail / tw;
            }
            out.push(super::text(
                at + DVec2::new(1.0, 1.2),
                th,
                0.0,
                Anchor::BottomLeft,
                value,
                style.thin,
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::draw2d::Prim;

    fn texts(s: &[Stroke]) -> Vec<String> {
        s.iter()
            .filter_map(|s| match &s.prim {
                Prim::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn table_grid_and_texts() {
        let s = Style::default();
        let t = Table {
            widths: vec![Some(10.0), None, Some(15.0)],
            align: vec![Align::Center, Align::Left, Align::Right],
            rows: vec![
                vec!["Item".into(), "Part number".into(), "Qty".into()],
                vec!["1".into(), "Bracket".into(), "2".into()],
            ],
            header: true,
            ..Table::default()
        };
        let size = t.size(&s);
        assert!((size.y - 14.0).abs() < 1e-9);
        let out = t.strokes(DVec2::new(0.0, 100.0), &s);
        assert_eq!(
            texts(&out),
            ["Item", "Part number", "Qty", "1", "Bracket", "2"]
        );
        // Header rule with the frame pen.
        assert!(out.iter().any(
            |st| matches!(st.prim, Prim::Line { a, b } if a.y == 93.0 && b.y == 93.0)
                && st.pen == s.frame
        ));
    }

    #[test]
    fn upward_tables_stand_on_their_origin() {
        let s = Style::default();
        let t = Table {
            rows: vec![vec!["1".into()], vec!["2".into()]],
            growth: Growth::Up,
            ..Table::default()
        };
        let out = t.strokes(DVec2::ZERO, &s);
        let Prim::Polyline { points, .. } = &out[0].prim else {
            panic!()
        };
        assert!(points.iter().all(|p| p.y >= 0.0));
    }

    #[test]
    fn title_block_cells_tile_the_block() {
        let area: f64 = title_block_cells().iter().map(|(_, c)| c[2] * c[3]).sum();
        assert!((area - TITLE_BLOCK_WIDTH * 4.0 * TITLE_ROW).abs() < 1e-9);
        let s = Style::default();
        let out = title_block(
            DVec2::new(410.0, 10.0),
            &[
                (TitleField::Title, "Bracket".into()),
                (TitleField::Sheet, "1/1".into()),
            ],
            &s,
        );
        let t = texts(&out);
        assert!(t.contains(&"Bracket".to_string()) && t.contains(&"1/1".to_string()));
        assert!(t.contains(&"Legal owner".to_string()));
        let Prim::Polyline { points, .. } = &out[0].prim else {
            panic!()
        };
        assert_eq!(points[1], DVec2::new(410.0, 10.0));
    }
}
