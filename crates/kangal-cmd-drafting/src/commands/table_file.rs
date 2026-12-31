// SPDX-License-Identifier: AGPL-3.0-or-later
//! Table from File (`drw_table_file`, docs/design/drawing-views.md): the
//! rows of a CSV or tab separated file as a table on the sheet, which
//! follows the file unless told otherwise.

use super::dim_rows::flag;
use super::drawing_annots::{need_drawing, point_request};
use crate::command::{Command, Cx, Field, FieldValue, FileRequest, Flow, Request, SelItem};
use crate::drawing;
use crate::drawing_annot::{SheetTable, TableContent};
use crate::drawing_display::{MARGIN, MARGIN_LEFT};
use glam::DVec2;

pub struct TableFile {
    rows: Vec<Vec<String>>,
    /// Where they were read.
    file: String,
    /// The first row holds the column names.
    header: bool,
    /// Update takes the rows of the file again when it changed.
    follows: bool,
}

impl TableFile {
    pub fn new() -> Self {
        TableFile {
            rows: Vec::new(),
            file: String::new(),
            header: true,
            follows: true,
        }
    }

    fn place(&mut self, cx: &mut Cx, at: DVec2) -> Result<Flow, &'static str> {
        if self.rows.is_empty() {
            return Err("err_drw_no_table_file");
        }
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        let id = d.take_id();
        d.active_mut().tables.push(SheetTable {
            id,
            content: TableContent::Cells {
                rows: self.rows.clone(),
                header: self.header,
                file: self.follows.then(|| self.file.clone()),
                look: Default::default(),
            },
            at: at.to_array(),
        });
        cx.selection = vec![SelItem::Feature(drawing::item(id))];
        Ok(Flow::Finish)
    }
}

impl Command for TableFile {
    fn id(&self) -> &'static str {
        "drw_table_file"
    }

    fn prompt(&self) -> &'static str {
        if self.rows.is_empty() {
            "prompt_drw_table_file"
        } else {
            "prompt_drw_table_place"
        }
    }

    fn request(&self) -> Request {
        Request {
            point: !self.rows.is_empty(),
            ..point_request()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.drawing.table = None;
        cx.file_request = Some(FileRequest::Import);
        need_drawing(cx)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if let Some((file, rows)) = cx.drawing.table.take() {
            // The file as it is now, not as an older table of it found it.
            cx.drawing
                .table_files
                .insert(file.clone(), Some(rows.clone()));
            (self.file, self.rows) = (file, rows);
        }
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_drw_table_read",
                value: FieldValue::Count(self.rows.len()),
            },
            flag("f_drw_table_header", self.header),
            flag("f_drw_table_follows", self.follows),
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_table_header", FieldValue::Bool(b)) => self.header = b,
            ("f_drw_table_follows", FieldValue::Bool(b)) => self.follows = b,
            _ => {}
        }
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        self.place(cx, p).unwrap_or(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let top = d.active().size().y - MARGIN - 5.0;
        self.place(cx, DVec2::new(MARGIN_LEFT + 5.0, top))
    }
}
