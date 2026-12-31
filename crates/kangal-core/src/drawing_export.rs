// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > Print..., Export PDF..., Export DXF... and Export SVG... of the active drawing
//! (docs/design/drafting.md §5): the sheets from [`Session::drawing_sheets`], written by
//! [`crate::drawing_paper`] (PDF, DXF) and [`crate::export::svg`], handed to the
//! front end as a [`FileRequest::Export`] to store or a [`FileRequest::Print`] to show.

use crate::command::FileRequest;
use crate::drawing_paper::{dxf_sheet, paper, Stamp};
use crate::export::svg;
use crate::session::Session;

/// The drawing export commands.
pub const DRAWING_EXPORTS: [&str; 4] = [
    "drawing_print",
    "drawing_export_pdf",
    "drawing_export_dxf",
    "drawing_export_svg",
];

impl Session {
    /// Asks the front end for a picture of the 3D view, to print or to keep.
    /// False without a document that has one.
    pub(crate) fn picture(&mut self, print: bool) -> bool {
        let doc = &self.cx.doc;
        if !self.has_document() || doc.is_drawing() || self.is_design_graph() {
            return false;
        }
        let name = doc.state.name.clone();
        self.cx.file_request = Some(FileRequest::Picture { name, print });
        true
    }

    /// Is menu entry `id` shown now? The drawing exports only while a
    /// drawing is active; everything else always.
    pub fn menu_shown(&self, id: &str) -> bool {
        id == "drawing_print" || !DRAWING_EXPORTS.contains(&id) || self.drawing_sheet().is_some()
    }

    /// Runs a drawing export: every sheet as a PDF page, or the active sheet
    /// as DXF or SVG. False (nothing done) when no drawing is active.
    pub(crate) fn drawing_export(&mut self, id: &str) -> bool {
        if id == "drawing_print" && self.drawing_sheet().is_none() {
            return self.picture(true);
        }
        let name = self.cx.doc.state.name.clone();
        let (extension, bytes) = match id {
            "drawing_print" | "drawing_export_pdf" => {
                let stamp = Stamp::of(&self.cx);
                let made = paper(&self.cx.doc, &self.cx.drawing, stamp.as_ref());
                let Some(bytes) = made else {
                    return false;
                };
                ("pdf", bytes)
            }
            "drawing_export_svg" => match self.drawing_sheet() {
                Some(sheet) => ("svg", svg::write(&sheet).into_bytes()),
                None => return false,
            },
            _ => {
                let Some(sheet) = self.cx.doc.drawing().map(|d| d.active_sheet) else {
                    return false;
                };
                let stamp = Stamp::of(&self.cx);
                let made = dxf_sheet(&self.cx.doc, &self.cx.drawing, sheet, stamp.as_ref());
                let Some((bytes, drawn)) = made else {
                    return false;
                };
                if drawn > 0 {
                    self.cx.note = Some(("note_dxf_drawn", drawn.to_string()));
                    self.take_note();
                }
                ("dxf", bytes)
            }
        };
        let typed = self.cx.doc.drawing().map(crate::drawing_check::typed_count);
        if let Some(n) = typed.filter(|n| *n > 0) {
            self.cx.note = Some(("note_drw_typed", n.to_string()));
            self.take_note();
        }
        self.cx.file_request = Some(match id {
            "drawing_print" => FileRequest::Print { name, bytes },
            _ => FileRequest::Export {
                name,
                extension,
                bytes,
            },
        });
        true
    }
}
