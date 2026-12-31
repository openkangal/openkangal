// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a dialog that shows two states of a drawing over each other
//! (docs/design/hand-over.md, "Two states of a drawing"): which sheet, what
//! to show of it, the list of what changed, and a PDF of it all.

use crate::command::{Cx, Field, FieldValue, FileRequest, ListRow};
use crate::drawing_compare::{DrawingComparison, Row, SheetPair};
use crate::export::pdf;
use crate::i18n::{tr, Lang};
use crate::shape_compare::{View, VIEWS};
use kangal_kernel::draw2d::Sheet;
use std::sync::Arc;

#[derive(Default)]
pub struct CompareSheets {
    found: Option<Result<Arc<DrawingComparison>, String>>,
    sheet: usize,
    view: View,
    /// Views laid on each other.
    laid: bool,
    row: Option<usize>,
    /// No drawing is in front, so that the sheet is not seen.
    unseen: bool,
    shown: Option<Sheet>,
}

fn differs(s: &SheetPair) -> bool {
    s.alone.is_some() || !s.rows(false).is_empty()
}

impl CompareSheets {
    /// Takes what the workspace found; true when it did.
    pub fn sync(&mut self, cx: &mut Cx) -> bool {
        let Some(found) = cx.compare.sheets.take() else {
            return false;
        };
        *self = CompareSheets {
            unseen: cx.doc.drawing().is_none(),
            ..CompareSheets::default()
        };
        if let Ok(c) = &found {
            self.sheet = c.sheets.iter().position(differs).unwrap_or(0);
        }
        self.found = Some(found);
        self.draw();
        true
    }

    pub fn clear(&mut self) {
        *self = CompareSheets::default();
    }

    pub fn is_shown(&self) -> bool {
        self.found.is_some()
    }

    /// The sheet shown in place of the drawing's own.
    pub fn sheet(&self) -> Option<&Sheet> {
        self.shown.as_ref()
    }

    fn comparison(&self) -> Option<&DrawingComparison> {
        self.found.as_ref()?.as_ref().ok().map(|c| &**c)
    }

    fn pair(&self) -> Option<&SheetPair> {
        self.comparison()?.sheets.get(self.sheet)
    }

    fn changes(&self) -> Vec<Row> {
        self.pair().map_or(Vec::new(), |p| p.rows(self.laid))
    }

    fn draw(&mut self) {
        let framed = self.row.and_then(|k| self.changes().get(k)?.at);
        let shown = self.pair().map(|p| p.picture(self.laid, self.view, framed));
        self.shown = shown;
    }

    pub fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let mut out = vec![field("f_shc_state", FieldValue::Text)];
        let (Some(c), Some(pair)) = (self.comparison(), self.pair()) else {
            return out;
        };
        let list = |rows, selected| FieldValue::List { rows, selected };
        out.push(field(
            "f_shd_sheets",
            list(c.sheets.len(), Some(self.sheet)),
        ));
        let view = View::ALL.iter().position(|v| *v == self.view);
        out.push(field(
            "f_shc_view",
            FieldValue::Choice {
                options: &VIEWS,
                selected: view.unwrap_or(0),
            },
        ));
        if pair.can_lay() {
            out.push(field("f_shd_laid", FieldValue::Bool(self.laid)));
        }
        out.push(field("f_shd_colours", FieldValue::Info("shd_colours")));
        out.push(field("f_shd_changes", list(self.changes().len(), self.row)));
        out.push(field("f_shd_pdf", FieldValue::Button { enabled: true }));
        out
    }

    pub fn text(&self, key: &str, lang: Lang) -> Option<String> {
        if key != "f_shc_state" {
            return None;
        }
        let c = match self.found.as_ref()? {
            Ok(c) => c,
            Err(why) => return Some(why.clone()),
        };
        let mut text = match c.differing() {
            0 => tr(lang, "shd_nothing").to_owned(),
            n => tr(lang, "shd_count")
                .replace("{n}", &n.to_string())
                .replace("{all}", &c.sheets.len().to_string()),
        };
        text = text
            .replace("{old}", &c.old_title)
            .replace("{new}", &c.new_title);
        if self.unseen {
            text.push(' ');
            text.push_str(tr(lang, "shd_unseen"));
        }
        Some(text)
    }

    pub fn rows(&self, key: &str) -> Option<Vec<ListRow>> {
        let text = |t: String| ListRow {
            key: "",
            items: Vec::new(),
            text: Some(t),
        };
        match key {
            "f_shd_sheets" => {
                let sheets = self.comparison().map_or(&[][..], |c| &c.sheets).iter();
                let mark = |s: &SheetPair| match differs(s) {
                    true => format!("{} *", s.name),
                    false => s.name.clone(),
                };
                Some(sheets.map(|s| text(mark(s))).collect())
            }
            "f_shd_changes" => {
                let rows = self.changes().into_iter();
                Some(rows.map(|r| text(r.text)).collect())
            }
            _ => None,
        }
    }

    pub fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_shc_view", FieldValue::Choice { selected, .. }) => {
                self.view = View::ALL[selected.min(View::ALL.len() - 1)];
            }
            ("f_shd_laid", FieldValue::Bool(on)) => {
                self.laid = on;
                self.row = None;
            }
            _ => return,
        }
        self.draw();
    }

    pub fn select_row(&mut self, key: &str, row: Option<usize>) {
        let sheets = self.comparison().map_or(0, |c| c.sheets.len());
        match key {
            "f_shd_sheets" => {
                let Some(row) = row.filter(|&k| k < sheets) else {
                    return;
                };
                (self.sheet, self.row, self.laid) = (row, None, false);
            }
            "f_shd_changes" => self.row = row.filter(|&k| k < self.changes().len()),
            _ => return,
        }
        self.draw();
    }

    /// The button that keeps the overlay: a page a sheet, as shown.
    pub fn press(&self, cx: &mut Cx, key: &str) {
        let Some(c) = self.comparison().filter(|_| key == "f_shd_pdf") else {
            return;
        };
        let page = |s: &SheetPair| s.picture(self.laid, self.view, None);
        let pages: Vec<Sheet> = c.sheets.iter().map(page).collect();
        let name = format!("{} - {}", c.old_title, c.new_title);
        cx.file_request = Some(FileRequest::Export {
            bytes: pdf::write(&pages, &name),
            name: crate::export::names::safe(&name),
            extension: "pdf",
        });
    }
}
