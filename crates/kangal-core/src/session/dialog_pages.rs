// SPDX-License-Identifier: AGPL-3.0-or-later
//! A dialog of many rows (`Command::pages`): its pages, the marks and the
//! help of its rows, and rows that are folded away.

use super::Session;
use crate::command::{Chart, DialogColumns, DialogPages, Dot, Field, Level, RowNote, Sheet};

impl Session {
    /// How the open dialog is laid out in pages, if it is.
    pub fn dialog_pages(&self) -> Option<DialogPages> {
        self.active.as_ref()?.pages()
    }

    /// Row `key` of the open dialog, shown or folded away on another page.
    pub fn dialog_row(&self, key: &str) -> Option<Field> {
        let shown = self.dialog()?.into_iter().find(|f| f.key == key);
        shown.or_else(|| self.active.as_ref()?.folded_field(key))
    }

    /// How row `key` stands to its default.
    pub fn row_note(&self, key: &str) -> RowNote {
        self.active
            .as_ref()
            .map_or_else(RowNote::default, |c| c.row_note(key))
    }

    /// What row `key` does, in words; empty when the command says nothing.
    pub fn row_help(&self, key: &str) -> String {
        self.active
            .as_ref()
            .map_or_else(String::new, |c| c.row_help(key, self.lang))
    }

    /// Whether text row `key` is reported at every letter typed.
    pub fn live_text(&self, key: &str) -> bool {
        self.active.as_ref().is_some_and(|c| c.live_text(key))
    }

    /// The file the user chose (`FileRequest::Text`) for row `field` of the
    /// open dialog, which ignores a row it does not have. `location` is empty
    /// where files have no place (a browser).
    pub fn text_file(&mut self, field: &str, location: &str, text: &str) {
        if field == crate::session_catalogue::FILE_ROW {
            return self.catalogue_file(location, text);
        }
        if field == crate::session_shortcuts::FILE_ROW {
            return self.shortcuts_file(location, text);
        }
        self.with_command(|c, _| c.file_chosen(field, location));
        self.set_field_text(field, text);
    }

    /// The three columns of the open dialog, if it is that wide.
    pub fn dialog_columns(&self) -> Option<DialogColumns> {
        self.active.as_ref()?.columns()
    }

    /// The table of row `key` of the open dialog.
    pub fn sheet(&self, key: &str) -> Sheet {
        (self.active.as_ref()).map_or_else(Sheet::default, |c| c.sheet(key))
    }

    /// The chart of row `key` of the open dialog.
    pub fn chart(&self, key: &str) -> Chart {
        (self.active.as_ref()).map_or_else(Chart::default, |c| c.chart(key))
    }

    /// The points of chart `key` that can be dragged; one is moved with
    /// [`Session::set_field_text`]: the key `key[#n]` and the text `x; y`.
    pub fn chart_handles(&self, key: &str) -> Vec<[f64; 2]> {
        (self.active.as_ref()).map_or_else(Vec::new, |c| c.chart_handles(key))
    }

    /// The named points of chart `key`; one is clicked with
    /// [`Session::set_field_text`]: the key `key[#n]` and no text.
    pub fn chart_dots(&self, key: &str) -> Vec<Dot> {
        (self.active.as_ref()).map_or_else(Vec::new, |c| c.chart_dots(key))
    }

    /// The point `cell` (`#n`) of [`Session::chart_dots`] was clicked.
    pub(super) fn pick_dot(&mut self, key: &str, cell: &str) {
        let at = cell.trim().strip_prefix('#').and_then(|n| n.parse().ok());
        let count = self.chart_dots(key).len();
        self.error = match at.filter(|at| *at < count) {
            Some(at) => (self.with_command(|c, _| c.pick_dot(key, at))).and_then(Result::err),
            None => Some("err_field_disabled"),
        };
    }

    /// The point `cell` (`#n`) of the chart `key` was dragged to `text`.
    pub(super) fn move_handle(&mut self, key: &str, cell: &str, text: &str) {
        let at = cell.trim().strip_prefix('#').and_then(|n| n.parse().ok());
        let mut numbers = text.split(';').map(|v| v.trim().parse::<f64>());
        let to = match (numbers.next(), numbers.next(), numbers.next()) {
            (Some(Ok(x)), Some(Ok(y)), None) if x.is_finite() && y.is_finite() => Some([x, y]),
            _ => None,
        };
        let count = self.chart_handles(key).len();
        self.error = match (at.filter(|at| *at < count), to) {
            (Some(at), Some(to)) => {
                (self.with_command(|c, _| c.move_handle(key, at, to))).and_then(Result::err)
            }
            _ => Some("err_field_disabled"),
        };
    }

    /// How the rows of list `key` stand in a tree; empty: a plain list.
    pub fn list_levels(&self, key: &str) -> Vec<Level> {
        (self.active.as_ref()).map_or_else(Vec::new, |c| c.levels(key))
    }

    /// Text typed into the cell `cell` of table `key`.
    pub(super) fn set_cell(&mut self, key: &str, cell: &str, text: &str) {
        let sheet = self.sheet(key);
        let place = sheet.place(cell);
        self.error = match place {
            Some(at) if sheet.takes(at) => {
                (self.with_command(|c, cx| c.set_cell(cx, key, at, text))).and_then(Result::err)
            }
            _ => {
                let why = place.and_then(|at| self.active.as_ref()?.cell_refusal(key, at));
                why.or(Some("err_field_disabled"))
            }
        };
    }
}
