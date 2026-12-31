// SPDX-License-Identifier: AGPL-3.0-or-later
//! The decimal sign of the person where texts are shown and typed
//! (docs/design/parameters.md §6).
//!
//! Decision: only a window asks here. [`Session::field_text`], the rows of a
//! list, the journal and the answers to agents keep the point in what a
//! command wrote, so that a program that reads them needs no settings.

use super::Session;
use crate::command::{cell_name, Cell};
use crate::units::settings;

impl Session {
    /// The person chose one of [`settings::SIGNS`] beside the units.
    pub fn choose_decimal_sign(&mut self, sign: usize) {
        let mut options = self.options().clone();
        settings::choose_sign(&mut options, sign);
        self.change_options(options);
    }

    /// `text` as the person reads it (`Style::said`).
    pub fn said(&self, text: &str) -> String {
        self.number_format().style.said(text).into_owned()
    }

    /// The text of cell `at` of table `key` as the person reads it. A cell to
    /// type into is turned only when it holds a number: a name is typed
    /// further as it is.
    pub fn cell_text(&self, key: &str, at: (usize, usize), cell: &Cell) -> String {
        if !cell.edit {
            return self.said(&cell.text);
        }
        match is_number(&cell.text) && self.is_number_cell(key, at, cell) {
            true => self.number_format().style.figure(&cell.text),
            false => cell.text.clone(),
        }
    }

    /// The first column is mostly one of names, and `12` can be one: there
    /// only the command knows.
    fn is_number_cell(&self, key: &str, at: (usize, usize), cell: &Cell) -> bool {
        let command = self.active.as_ref();
        cell.options.is_empty()
            && (command.is_some_and(|c| c.takes_number(key, Some(at)))
                || at.1 > 0 && is_number(&cell.text))
    }

    /// `text` typed into row or cell `key` as every reader and every macro
    /// understands it: a number without signs between its thousands, with a
    /// point. `None`: no number is asked for, or nothing was changed.
    pub(super) fn typed_number(&self, key: &str, text: &str) -> Option<String> {
        let command = self.active.as_ref()?;
        let asked = match cell_name(key) {
            Some((table, cell)) => {
                let sheet = self.sheet(table);
                let at = sheet.place(cell)?;
                let own = sheet.rows.get(at.0)?.cells.get(at.1)?;
                // A number left as it is shown keeps the digits it has.
                own.text != text.trim() && self.is_number_cell(table, at, own)
            }
            None => command.takes_number(key, None) && command.text(key, self.lang) != text.trim(),
        };
        let style = self.number_format().style;
        asked.then(|| style.plain_number(text).into_owned())
    }
}

/// One number, with a point.
fn is_number(text: &str) -> bool {
    let is_figure = |c: char| c.is_ascii_digit() || "+-.eE".contains(c);
    text.chars().all(is_figure) && text.parse::<f64>().is_ok()
}
