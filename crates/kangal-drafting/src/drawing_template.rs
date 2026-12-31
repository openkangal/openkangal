// SPDX-License-Identifier: AGPL-3.0-or-later
//! A title block, or a whole frame with its title block, taken from a DXF
//! file (docs/design/drawing-views.md): its lines and texts are kept in the
//! sheet, and a text that names a field between angle brackets, as
//! `<PartNumber>` or `Scale <Scale>`, is written with its value. The fields
//! are those of the sheet and of the part or product it shows, any parameter
//! and property included.

use crate::drafting_symbols::Style;
use crate::drawing::DrawingSheet;
use crate::drawing_annot::linked_text;
use crate::drawing_block::{Block, StoredStroke};
use crate::drawing_pens::{MARGIN, MARGIN_LEFT};
use glam::DVec2;
use kangal_base::unit_system::UnitSystem;
use kangal_exchange::export::dxf_import::DxfDrawing;
use kangal_kernel::draw2d::{Prim, Stroke};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What stands on a sheet in place of the built-in title block.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetTemplate {
    /// The file it was read from, without folders.
    pub name: String,
    /// It has a frame of its own: the built-in one is not drawn, and it lies
    /// on the paper where the file has it. Else it is a title block in the
    /// lower right corner of the frame.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
    /// The lower left corner of its box in the file, mm.
    pub origin: [f64; 2],
    pub size: [f64; 2],
    /// Its strokes, from that corner.
    pub strokes: Vec<StoredStroke>,
}

/// The fields a sheet always has; one with nothing to say is left empty.
pub const FIELDS: [&str; 18] = [
    "Title",
    "DrawingNumber",
    "PartNumber",
    "Description",
    "Nomenclature",
    "Revision",
    "PartRevision",
    "Material",
    "Mass",
    "Scale",
    "Sheet",
    "Sheets",
    "Format",
    "Date",
    "Created by",
    "Approved by",
    "Document",
    // Filled from the vault when a paper is made; else empty.
    "State",
];

/// The property a paper made at release has its day in: the field `Date`
/// says it instead of the day the drawing was begun.
pub const RELEASED_ON: &str = "Released on";

impl SheetTemplate {
    /// That of the DXF drawing read from file `name`, for `sheet`: one about
    /// as large as the paper is a whole frame.
    pub fn of_dxf(name: &str, dxf: &DxfDrawing, sheet: &DrawingSheet) -> SheetTemplate {
        let size = dxf.max - dxf.min;
        let paper = sheet.size();
        let whole = size.x >= 0.8 * (paper.x - MARGIN_LEFT - MARGIN)
            && size.y >= 0.8 * (paper.y - 2.0 * MARGIN);
        let b = Block::of_dxf(0, name, dxf, DVec2::ZERO);
        SheetTemplate {
            name: b.name,
            whole,
            origin: dxf.min.to_array(),
            size: b.size,
            strokes: b.strokes,
        }
    }

    /// Where its lower left corner goes on a sheet of `paper`.
    fn position(&self, paper: DVec2) -> DVec2 {
        let (origin, size) = (DVec2::from_array(self.origin), DVec2::from_array(self.size));
        if !self.whole {
            return DVec2::new(paper.x - MARGIN - size.x, MARGIN);
        }
        // Where the file has it, when that is on the paper; else centred.
        let slack = 1.0;
        let on = origin.cmpge(DVec2::splat(-slack)).all()
            && (origin + size).cmple(paper + DVec2::splat(slack)).all();
        if on {
            origin
        } else {
            (paper - size) / 2.0
        }
    }

    /// Its strokes on a sheet of `paper`, the fields written with `values`.
    pub fn strokes_on(&self, paper: DVec2, values: &BTreeMap<String, String>) -> Vec<Stroke> {
        let at = self.position(paper);
        self.strokes
            .iter()
            .map(|s| {
                let mut s = s.stroke();
                if let Prim::Text { text, .. } = &mut s.prim {
                    *text = linked_text(text, values);
                }
                s.prim = s.prim.placed(1.0, at);
                s
            })
            .collect()
    }

    /// The room its title block takes, for views to keep clear of: a whole
    /// frame says nothing of where its own is.
    pub fn block_size(&self) -> Option<DVec2> {
        (!self.whole).then(|| DVec2::from_array(self.size))
    }
}

/// A mass as a drawing that keeps `units` writes it: grams below one
/// kilogram, pounds in a drawing in inches.
pub fn mass_text(kg: f64, units: Option<UnitSystem>) -> String {
    let style = Style::default();
    if let Some(UnitSystem::Inch | UnitSystem::FootInch) = units {
        return format!("{} lb", style.number(kg / 0.453_592_37, 0.001));
    }
    if kg < 1.0 {
        format!("{} g", style.number(kg * 1000.0, 0.1))
    } else {
        format!("{} kg", style.number(kg, 0.001))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mass_in_grams_or_kilograms() {
        assert_eq!(mass_text(0.0405, None), "40.5 g");
        assert_eq!(mass_text(12.3456, None), "12.346 kg");
    }
}
