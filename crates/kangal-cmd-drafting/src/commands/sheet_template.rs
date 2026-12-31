// SPDX-License-Identifier: AGPL-3.0-or-later
//! Title Block from File (`drw_sheet_template`, docs/design/
//! drawing-views.md): a DXF file with the company's title block, or its
//! whole frame, takes the place of the built-in one on the sheets of the
//! drawing. A text of the file such as `<PartNumber>` is written with the
//! value of that field. The title blocks the drawing has are listed, so that
//! the first sheet can have another than those after it.

use super::dim_rows::choice;
use crate::command::{Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request};
use crate::drawing_template::SheetTemplate;
use crate::export::dxf_import::DxfDrawing;

const LIST: &str = "f_drw_template";
const OPEN: &str = "f_drw_template_open";
const SHEETS: &str = "f_drw_template_sheets";

/// The sheets it goes on.
const ON: &[&str] = &[
    "drw_template_all",
    "drw_template_this",
    "drw_template_following",
];
const THIS: usize = 1;
const FOLLOWING: usize = 2;

#[derive(Default)]
pub struct TemplateCommand {
    /// Those the sheets of the drawing have, each once.
    known: Vec<SheetTemplate>,
    /// The file read: its name and its strokes.
    file: Option<(String, DxfDrawing)>,
    /// The row chosen: 0 the built-in one, then the known ones, then the
    /// file.
    chosen: usize,
    sheets: usize,
}

impl TemplateCommand {
    fn names(&self) -> impl Iterator<Item = &str> {
        let known = self.known.iter().map(|t| t.name.as_str());
        known.chain(self.file.iter().map(|(name, _)| name.as_str()))
    }

    /// The row of the file read.
    fn file_row(&self) -> usize {
        1 + self.known.len()
    }
}

impl Command for TemplateCommand {
    fn id(&self) -> &'static str {
        "drw_sheet_template"
    }

    fn prompt(&self) -> &'static str {
        if self.names().next().is_some() {
            "prompt_drw_template_ok"
        } else {
            "prompt_drw_template_file"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        for t in d.sheets.iter().filter_map(|s| s.template.as_ref()) {
            if !self.known.contains(t) {
                self.known.push(t.clone());
            }
        }
        let has = d.active().template.as_ref();
        let row = has.and_then(|t| self.known.iter().position(|k| k == t));
        self.chosen = row.map_or(0, |k| k + 1);
        cx.drawing.dxf = None;
        // With none to choose from, the file is what is wanted.
        if self.known.is_empty() {
            cx.file_request = Some(FileRequest::Import);
        }
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if let Some(file) = cx.drawing.dxf.take() {
            self.file = Some(file);
            self.chosen = self.file_row();
        }
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: LIST,
                value: FieldValue::List {
                    rows: 1 + self.names().count(),
                    selected: Some(self.chosen),
                },
            },
            Field {
                key: OPEN,
                value: FieldValue::Button { enabled: true },
            },
            choice(SHEETS, ON, self.sheets),
        ]
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (LIST, FieldValue::List { selected, .. }) => self.select_row(cx, LIST, selected),
            (SHEETS, FieldValue::Choice { selected, .. }) => {
                self.sheets = selected.min(ON.len() - 1)
            }
            _ => {}
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        let rows = 1 + self.names().count();
        if let (LIST, Some(k)) = (key, row.filter(|k| *k < rows)) {
            self.chosen = k;
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == OPEN {
            cx.file_request = Some(FileRequest::Import);
        }
        Ok(Flow::Continue)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != LIST {
            return Vec::new();
        }
        let built_in = ListRow {
            key: "drw_template_built_in",
            items: Vec::new(),
            text: None,
        };
        let files = self.names().map(|n| ListRow::plain(n.to_owned()));
        std::iter::once(built_in).chain(files).collect()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let active = d.active().id;
        if self.sheets == FOLLOWING && d.sheets.len() < 2 {
            return Err("err_drw_template_one_sheet");
        }
        let file = self
            .file
            .as_ref()
            .filter(|_| self.chosen == self.file_row());
        let known = self.chosen.checked_sub(1).and_then(|k| self.known.get(k));
        let mut sheets = d.sheets.clone();
        for (k, sheet) in sheets.iter_mut().enumerate() {
            let leaves = match self.sheets {
                THIS => sheet.id != active,
                FOLLOWING => k == 0,
                _ => false,
            };
            if leaves {
                continue;
            }
            // A whole frame or a block: that depends on the sheet's paper.
            sheet.template = match file {
                Some((name, dxf)) => Some(SheetTemplate::of_dxf(name, dxf, sheet)),
                None => known.cloned(),
            };
            if sheet.template.is_some() {
                sheet.no_title_block = false;
            }
        }
        if sheets == d.sheets {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        if let Some(d) = cx.doc.drawing_mut() {
            d.sheets = sheets;
        }
        Ok(Flow::Finish)
    }
}
