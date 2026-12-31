// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insert DXF (docs/design/drafting.md, "Blocks"): a DXF drawing read into
//! the active sheet as a stored 2D block (a frame and title block drawn
//! elsewhere, a logo, a 2D profile).
//!
//! The command asks the front end for a file (`FileRequest::Import`, which
//! offers DXF files while a drawing is active); the bytes come back through
//! `Session::import_file`, which reads them and hands the drawing to the
//! command (`Sources::dxf`, taken in `sync`). A click on the sheet then
//! puts the lower left corner of the block there; OK without a click
//! centres it on the sheet. One undo step.

use crate::command::{Command, Cx, Field, FieldValue, FileRequest, Flow, Request};
use crate::drawing;
use crate::drawing_block::Block;
use crate::export::dxf_import::DxfDrawing;
use glam::DVec2;

#[derive(Default)]
pub struct InsertDxf {
    /// The file read: its name and its strokes.
    file: Option<(String, DxfDrawing)>,
    scale: String,
}

impl InsertDxf {
    pub fn new() -> Self {
        InsertDxf {
            file: None,
            scale: "1:1".into(),
        }
    }

    fn place(&mut self, cx: &mut Cx, at: Option<DVec2>) -> Result<Flow, &'static str> {
        let (name, dxf) = self.file.as_ref().ok_or("err_drw_no_dxf")?;
        let scale = drawing::parse_scale(&self.scale).ok_or("err_drw_scale")?;
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let size = (dxf.max - dxf.min) * scale;
        let at = at.unwrap_or_else(|| (d.active().size() - size) / 2.0);
        cx.doc.checkpoint();
        let Some(d) = cx.doc.drawing_mut() else {
            return Err("err_drw_no_drawing");
        };
        let id = d.take_id();
        let mut block = Block::of_dxf(id, name, dxf, at);
        block.scale = scale;
        d.active_mut().blocks.push(block);
        Ok(Flow::Finish)
    }
}

impl Command for InsertDxf {
    fn id(&self) -> &'static str {
        "drw_insert_dxf"
    }

    fn prompt(&self) -> &'static str {
        if self.file.is_some() {
            "prompt_drw_place_block"
        } else {
            "prompt_drw_choose_dxf"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: self.file.is_some(),
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        cx.drawing.dxf = None;
        cx.file_request = Some(FileRequest::Import);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if let Some(file) = cx.drawing.dxf.take() {
            self.file = Some(file);
        }
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field {
            key: "f_drw_scale",
            value: FieldValue::Edit,
        }]
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_drw_scale" => self.scale.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_drw_scale" {
            if drawing::parse_scale(text).is_none() {
                return Err("err_drw_scale");
            }
            self.scale = text.to_owned();
        }
        Ok(())
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        self.place(cx, Some(p)).unwrap_or(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.place(cx, None)
    }
}
