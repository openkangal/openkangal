// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lasting numbers and names of the rows of a design table
//! (docs/design/design-table.md, "Rows that stay"). A row keeps its number
//! whatever moves around it, and a number is never given twice: what points
//! to a row (the active configuration, a component of a product) goes on
//! pointing to the same one after the table was sorted, cut or read again.

use super::table::{header_name, DesignTable};

/// The lasting number of a row, unique in its table.
pub type RowId = u64;

/// Heads that say of themselves that they name the row.
const NAMES: [&str; 4] = ["name", "size", "row", "configuration"];
/// The head that holds the part number of a row.
const PART_NUMBER: &str = "part number";
const DESCRIPTION: &str = "description";

impl DesignTable {
    /// The number of every row. A table that never lost or moved one keeps
    /// none: its rows are 1, 2, 3 in order.
    pub fn ids(&self) -> Vec<RowId> {
        match self.row_ids.len() == self.rows.len() {
            true => self.row_ids.clone(),
            false => (1..=self.rows.len() as RowId).collect(),
        }
    }

    /// The number of row `i` (from 0).
    pub fn row_id(&self, i: usize) -> Option<RowId> {
        self.ids().get(i).copied()
    }

    /// Where the row numbered `id` stands now, from 0.
    pub fn row_at(&self, id: RowId) -> Option<usize> {
        self.ids().iter().position(|r| *r == id)
    }

    /// The column whose cells name the rows: one that drives nothing, with a
    /// text of its own in every row. One headed `Name`, `Size`, `Row` or
    /// `Configuration` comes first, then the part number, then the leftmost.
    pub fn name_column(&self) -> Option<usize> {
        let head = |c: usize| header_name(&self.columns[c]).to_lowercase();
        let free = |c: &usize| {
            let driven = self.links.iter().any(|l| l.column == *c);
            !driven && head(*c) != DESCRIPTION && names(&self.rows, *c)
        };
        let rank = |c: &usize| {
            let head = head(*c);
            match NAMES.iter().position(|n| *n == head) {
                Some(k) => k,
                None if head == PART_NUMBER => NAMES.len(),
                None => NAMES.len() + 1,
            }
        };
        (0..self.columns.len()).filter(free).min_by_key(rank)
    }

    /// The name of row `i` (from 0): its cell in the naming column, else its
    /// lasting number (`Row 3`).
    pub fn row_name(&self, i: usize) -> String {
        let cell = self.name_column().and_then(|c| self.rows.get(i)?.get(c));
        match cell {
            Some(text) => text.trim().to_owned(),
            None => format!("Row {}", self.row_id(i).unwrap_or(i as RowId + 1)),
        }
    }

    /// Every row by its lasting number, with its name.
    pub fn rows_named(&self) -> Vec<(RowId, String)> {
        let column = self.name_column();
        let name = |(id, row): (RowId, &Vec<String>)| {
            let cell = column.and_then(|c| row.get(c));
            let name = cell.map_or_else(|| format!("Row {id}"), |t| t.trim().to_owned());
            (id, name)
        };
        self.ids().into_iter().zip(&self.rows).map(name).collect()
    }

    fn cell_under(&self, i: usize, head: &str) -> Option<&str> {
        let c = self.column_named(head)?;
        let text = self.rows.get(i)?.get(c)?.trim();
        (!text.is_empty()).then_some(text)
    }

    /// What the column `Part number` says of row `i`.
    pub fn part_number_of(&self, i: usize) -> Option<&str> {
        self.cell_under(i, PART_NUMBER)
    }

    /// What the column `Description` says of row `i`.
    pub fn description_of(&self, i: usize) -> Option<&str> {
        self.cell_under(i, DESCRIPTION)
    }

    /// Takes new cells and tells every row again by what it was: by its name
    /// where the rows have names, else by its cells; what is left keeps the
    /// number of the row that stood at its place, if that one is gone. All
    /// others are new and get numbers never used before.
    pub(super) fn take_rows(&mut self, columns: Vec<String>, rows: Vec<Vec<String>>) {
        let before = self.ids();
        let mut made = self
            .rows_made
            .max(before.iter().copied().max().unwrap_or(0));
        let mut given: Vec<Option<RowId>> = vec![None; rows.len()];
        let mut left: Vec<usize> = (0..self.rows.len()).collect();
        // The columns of both, by their heads.
        let same: Vec<(usize, usize)> = (self.columns.iter().enumerate())
            .filter_map(|(old, head)| {
                let head = header_name(head);
                let new = columns.iter().position(|c| header_name(c) == head)?;
                Some((old, new))
            })
            .collect();
        let named = self
            .name_column()
            .and_then(|old| same.iter().find(|s| s.0 == old))
            .filter(|(_, new)| names(&rows, *new))
            .copied();
        let alike = |old: usize, new: &[String]| match named {
            Some((a, b)) => self.rows[old][a].trim() == new[b].trim(),
            None => same
                .iter()
                .all(|(a, b)| self.rows[old][*a].trim() == new[*b].trim()),
        };
        // One that did not move is the same row, before an equal one is.
        for stays in [true, false] {
            for (i, row) in rows.iter().enumerate() {
                if given[i].is_some() || same.is_empty() {
                    continue;
                }
                let is_it = |k: &usize| (!stays || *k == i) && alike(*k, row);
                if let Some(at) = left.iter().position(is_it) {
                    given[i] = Some(before[left.remove(at)]);
                }
            }
        }
        for (i, id) in given.iter_mut().enumerate() {
            if id.is_some() {
                continue;
            }
            if let Some(at) = left.iter().position(|k| *k == i) {
                *id = Some(before[left.remove(at)]);
            }
        }
        let ids: Vec<RowId> = given
            .into_iter()
            .map(|id| {
                id.unwrap_or_else(|| {
                    made += 1;
                    made
                })
            })
            .collect();
        let count = rows.len() as RowId;
        let plain = made == count && ids.iter().copied().eq(1..=count);
        (self.columns, self.rows) = (columns, rows);
        (self.row_ids, self.rows_made) = match plain {
            true => (Vec::new(), 0),
            false => (ids, made),
        };
    }

    /// Do the numbers kept fit the rows, each once?
    pub(super) fn rows_told_apart(&self) -> bool {
        let mut ids = self.row_ids.clone();
        ids.sort_unstable();
        ids.dedup();
        ids.is_empty() || (ids.len() == self.rows.len() && self.row_ids.len() == ids.len())
    }
}

/// Has column `c` a text of its own in every row?
fn names(rows: &[Vec<String>], c: usize) -> bool {
    let mut seen = std::collections::HashSet::new();
    rows.iter().all(|r| {
        let text = r.get(c).map_or("", |t| t.trim());
        !text.is_empty() && seen.insert(text)
    })
}
