// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a surface symbol that are asked for less often (second
//! requirement, lay, allowance), the same when it is made and when it is
//! edited; and General Roughness (`drw_general_roughness`, docs/design/
//! drawing-sheets.md, "Signs on surfaces"), the symbol for the whole sheet.

use super::dim_rows::{choice, edit};
use super::drawing_annots::{add, need_drawing, point_request, Owner};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request};
use crate::drawing::{DrawingSheet, ItemId};
use crate::drawing_annot::{AnnotKind, StoredProcess};
use crate::drawing_pens::{MARGIN, TITLE_BLOCK};
use glam::DVec2;

/// Under More: positions b, d and e.
pub(super) const MORE: [&str; 3] = ["f_drw_rough_b", "f_drw_rough_d", "f_drw_rough_e"];

/// What row `key` of a surface symbol holds.
pub(super) fn cell<'a>(kind: &'a mut AnnotKind, key: &str) -> Option<&'a mut String> {
    match (kind, key) {
        (AnnotKind::Roughness { a, .. }, "f_drw_rough_a") => Some(a),
        (AnnotKind::Roughness { b, .. }, "f_drw_rough_b") => Some(b),
        (AnnotKind::Roughness { c, .. }, "f_drw_rough_c") => Some(c),
        (AnnotKind::Roughness { d, .. }, "f_drw_rough_d") => Some(d),
        (AnnotKind::Roughness { e, .. }, "f_drw_rough_e") => Some(e),
        (AnnotKind::GeneralRoughness { a, .. }, "f_drw_rough_general") => Some(a),
        _ => None,
    }
}

pub(super) fn process_row(process: StoredProcess) -> Field {
    let at = StoredProcess::ALL.iter().position(|p| *p == process);
    choice("f_drw_rough_process", StoredProcess::KEYS, at.unwrap_or(0))
}

pub struct GeneralSign {
    process: StoredProcess,
    /// Empty: the value most symbols of the sheet have.
    value: String,
    /// The one the sheet has already.
    old: Option<(ItemId, DVec2)>,
}

impl GeneralSign {
    pub fn new() -> Self {
        GeneralSign {
            process: StoredProcess::Removal,
            value: String::new(),
            old: None,
        }
    }

    fn place(&mut self, cx: &mut Cx, at: DVec2) -> Result<Flow, &'static str> {
        let kind = AnnotKind::GeneralRoughness {
            process: self.process,
            a: self.value.trim().to_owned(),
        };
        let Some((id, _)) = self.old else {
            return add(cx, Owner::Sheet, kind, at);
        };
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        if let Some(a) = d.sheet_annotation_mut(id) {
            (a.kind, a.at) = (kind, at.to_array());
        }
        Ok(Flow::Finish)
    }
}

/// Above the left end of the title block.
fn usual_place(sheet: &DrawingSheet) -> DVec2 {
    let block = crate::drawing_view::title_block_size(sheet).y;
    DVec2::new(
        sheet.size().x - MARGIN - TITLE_BLOCK.x + 10.0,
        MARGIN + block + 5.0,
    )
}

impl Command for GeneralSign {
    fn id(&self) -> &'static str {
        "drw_general_roughness"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_general_roughness"
    }

    fn request(&self) -> Request {
        point_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        need_drawing(cx)?;
        let notes = cx.doc.drawing().map(|d| &d.active().annotations);
        let there = notes.into_iter().flatten().find_map(|n| match &n.kind {
            AnnotKind::GeneralRoughness { process, a } => {
                Some((*process, a.clone(), (n.id, n.at())))
            }
            _ => None,
        });
        if let Some((process, value, old)) = there {
            (self.process, self.value, self.old) = (process, value, Some(old));
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![process_row(self.process), edit("f_drw_rough_general")]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_drw_rough_process", FieldValue::Choice { selected, .. }) = (key, value) {
            self.process = StoredProcess::ALL[selected.min(2)];
        }
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_drw_rough_general" => self.value.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_drw_rough_general" {
            self.value = text.to_owned();
        }
        Ok(())
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        self.place(cx, p).unwrap_or(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let sheet = cx.doc.drawing().ok_or("err_drw_no_drawing")?.active();
        let at = self.old.map_or_else(|| usual_place(sheet), |(_, at)| at);
        self.place(cx, at)
    }
}
