// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows of a dialog list of which several can be chosen: a click marks a
//! row or takes the mark off again.

use super::analysis_cases::text_row;
use crate::analysis::ItemId;
use crate::command::{FieldValue, ListRow, RowSign};

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Marks {
    rows: Vec<(ItemId, String)>,
    marked: Vec<ItemId>,
    /// The row clicked last.
    last: Option<usize>,
}

impl Marks {
    /// Lists `rows`; marks of rows that are gone go too.
    pub(crate) fn set_rows(&mut self, rows: Vec<(ItemId, String)>) {
        self.marked.retain(|m| rows.iter().any(|r| r.0 == *m));
        self.last = self.last.filter(|l| *l < rows.len());
        self.rows = rows;
    }

    pub(crate) fn mark_only(&mut self, ids: &[ItemId]) {
        self.marked = ids.to_vec();
        self.last = self.rows.iter().position(|r| ids.contains(&r.0));
    }

    /// Marks all rows, or none when all are marked.
    pub(crate) fn toggle_all(&mut self) {
        self.marked = match self.marked.len() == self.rows.len() {
            true => Vec::new(),
            false => self.rows.iter().map(|r| r.0).collect(),
        };
    }

    pub(crate) fn toggle(&mut self, id: ItemId) {
        self.last = self.rows.iter().position(|r| r.0 == id);
        match self.marked.iter().position(|m| *m == id) {
            Some(i) => {
                self.marked.remove(i);
            }
            None => self.marked.push(id),
        }
    }

    pub(crate) fn click(&mut self, row: Option<usize>) {
        if let Some(id) = row.and_then(|i| self.rows.get(i)).map(|r| r.0) {
            self.toggle(id);
        }
    }

    pub(crate) fn marked(&self) -> &[ItemId] {
        &self.marked
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub(crate) fn field(&self) -> FieldValue {
        FieldValue::List {
            rows: self.rows.len(),
            selected: self.last,
        }
    }

    pub(crate) fn list(&self) -> Vec<ListRow> {
        let texts = self.rows.iter().map(|r| r.1.clone());
        texts.map(text_row).collect()
    }

    pub(crate) fn sign(&self, row: usize) -> Option<RowSign> {
        let id = self.rows.get(row)?.0;
        self.marked.contains(&id).then_some(RowSign::Chosen)
    }
}
