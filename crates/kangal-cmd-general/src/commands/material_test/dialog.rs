// SPDX-License-Identifier: AGPL-3.0-or-later
//! Material from Test as a dialog.

use super::{rows, MaterialFromTest, FILE, POINTS, TESTS};
use crate::command::{
    Chart, Command, Cx, DialogColumns, Field, FieldValue, FileRequest, Flow, LibraryFile, ListRow,
    Request, Sheet,
};
use crate::i18n::Lang;

impl Command for MaterialFromTest {
    fn id(&self) -> &'static str {
        "material_from_test"
    }

    fn prompt(&self) -> &'static str {
        "prompt_material_from_test"
    }

    /// Enter ends the text typed into a cell; only OK keeps the law.
    fn enter_closes(&self) -> bool {
        false
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn columns(&self) -> Option<DialogColumns> {
        Some(DialogColumns {
            middle: rows::MIDDLE,
            right: rows::RIGHT,
        })
    }

    fn fields(&self) -> Vec<Field> {
        self.all_rows()
    }

    fn folded_field(&self, key: &str) -> Option<Field> {
        (key == FILE).then_some(Field {
            key: FILE,
            value: FieldValue::Edit,
        })
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            TESTS => self.tests.iter().map(|t| ListRow::plain(&t.name)).collect(),
            "f_mt_into" => std::iter::once("A new material")
                .chain(self.places.iter().map(|p| p.1.as_str()))
                .map(ListRow::plain)
                .collect(),
            _ => Vec::new(),
        }
    }

    fn sheet(&self, key: &str) -> Sheet {
        match (key, &self.fitted.law) {
            (POINTS, _) => {
                let creep = self.kind == super::Kind::Creep;
                let loops = self.kind == super::Kind::Cycles;
                self.test().sheet(self.kind.is_timed(), creep, loops)
            }
            (rows::RIGHT, Some(law)) => law.sheet(),
            _ => Sheet::default(),
        }
    }

    fn chart(&self, _key: &str) -> Chart {
        self.fitted.chart.clone()
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            "f_mt_test_name" => self.test().name.clone(),
            "f_mt_off" => self.fitted.off.clone(),
            "f_mt_notes" => self.fitted.notes.clone(),
            "f_mt_source" => self.source.clone(),
            "f_mt_name" => self.name.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            FILE | POINTS => {
                self.row = None;
                self.change(|t| t.paste(text))
            }
            "f_mt_test_name" => {
                self.change(|t| t.name = text.trim().to_owned());
                Ok(())
            }
            "f_mt_source" => {
                self.source = text.trim().to_owned();
                Ok(())
            }
            "f_mt_name" => {
                self.name = text.trim().to_owned();
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn takes_number(&self, key: &str, cell: Option<(usize, usize)>) -> bool {
        key == POINTS && cell.is_some()
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        match key {
            POINTS => self.change(|t| t.set(cell, text)),
            _ => Err("err_field_disabled"),
        }
    }

    /// The name of the file names the test and, where nothing was typed, the
    /// source.
    fn file_chosen(&mut self, key: &str, location: &str) {
        let name = location.rsplit(['/', '\\']).next().unwrap_or(location);
        if key == FILE && !name.is_empty() {
            self.test_mut().name = name.to_owned();
            if self.source.is_empty() {
                self.source = format!("Test, file {name}");
            }
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == POINTS {
            self.row = row.filter(|r| *r < self.test().points.len());
            return;
        }
        let Some(row) = row else { return };
        match key {
            TESTS if row < self.tests.len() => {
                self.chosen = row;
                self.row = None;
                self.refit();
            }
            "f_mt_into" if row <= self.places.len() => self.into = row,
            _ => {}
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.change_row(key, value);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_mt_add" => self.add_test(),
            "f_mt_drop" => self.drop_test(),
            "f_mt_open" => {
                cx.file_request = Some(FileRequest::Text {
                    field: FILE,
                    extensions: &["csv", "txt"],
                });
            }
            "f_mt_row_add" => {
                let row = self.row;
                self.row = Some(self.change(|t| t.add_row(row)));
            }
            "f_mt_row_drop" => {
                let row = self.row.take().ok_or("err_matw_no_row")?;
                self.change(|t| t.points.remove(row));
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.refusal().map_or(Ok(()), Err))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.store()?;
        // A project library is its file.
        let files = LibraryFile::changed(cx.library.projects(), &self.library);
        if !files.is_empty() {
            cx.file_request = Some(FileRequest::WriteLibraries { files });
        }
        cx.library = self.library.clone();
        Ok(Flow::Finish)
    }
}
