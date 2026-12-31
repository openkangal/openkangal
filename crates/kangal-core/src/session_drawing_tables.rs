// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables of a drawing that follow their file (docs/design/
//! drawing-views.md, "Tables from a file"): what a file says now
//! (linked_files.rs) is compared, and Update takes the new rows.

use crate::drawing::Drawing;
use crate::drawing_annot::TableContent;
use crate::drawing_bom::{table, BomRow};
use crate::drawing_source::Sources;
use crate::params::table::read_cells;
use crate::session::Session;

/// The rows the file of `content` has now, when they are others.
fn newer<'a>(sources: &'a Sources, content: &TableContent) -> Option<&'a Vec<Vec<String>>> {
    let TableContent::Cells {
        rows,
        file: Some(file),
        ..
    } = content
    else {
        return None;
    };
    let now = sources.table_files.get(file)?.as_ref()?;
    (now != rows).then_some(now)
}

/// Do files of tables of `d` say something else than the tables?
pub(crate) fn out_of_date(sources: &Sources, d: &Drawing) -> bool {
    let mut tables = d.sheets.iter().flat_map(|s| &s.tables);
    tables.any(|t| newer(sources, &t.content).is_some() || !bill_is_current(sources, d, &t.content))
}

/// Does the bill of material `content` say what its product says? True of
/// other tables, and while the product is not open.
fn bill_is_current(sources: &Sources, d: &Drawing, content: &TableContent) -> bool {
    let TableContent::Bom {
        view,
        rows,
        columns,
        cells,
        look,
        ..
    } = content
    else {
        return true;
    };
    let source = d.view(*view).and_then(|(_, v)| v.source.as_deref());
    let Some(src) = source.and_then(|s| sources.get(s)) else {
        return true;
    };
    // By what is read in it: an older file has less of each row.
    let shown = |rows: &[BomRow]| table(rows, look, columns, cells).rows;
    shown(rows) == shown(src.rows(look.levels))
}

/// Gives the tables of `d` the rows their files have now.
pub(crate) fn follow(sources: &Sources, d: &mut Drawing) {
    for t in d.sheets.iter_mut().flat_map(|s| s.tables.iter_mut()) {
        let now = newer(sources, &t.content).cloned();
        if let (Some(now), TableContent::Cells { rows, .. }) = (now, &mut t.content) {
            *rows = now;
        }
    }
}

impl Session {
    /// The front end read `file` (`None`: it cannot be read; its tables keep
    /// what they have). One that now differs is told to the user.
    pub(crate) fn drawing_table_file(&mut self, file: &str, bytes: Option<&[u8]>) {
        let rows = bytes.and_then(|b| read_cells(&String::from_utf8_lossy(b)).ok());
        let unreadable = rows.is_none();
        let files = &mut self.cx.drawing.table_files;
        let same = files.insert(file.to_owned(), rows.clone()) == Some(rows);
        if self.asked_for(file) {
            self.update_drawing();
            if unreadable {
                self.tell_of_file("note_drw_table_unreadable", file);
            }
        }
        if same {
            return;
        }
        let changed = self.cx.doc.drawing().is_some_and(|d| {
            let mut tables = d.sheets.iter().flat_map(|s| &s.tables);
            tables.any(|t| {
                matches!(&t.content, TableContent::Cells { file: Some(f), .. } if f == file)
                    && newer(&self.cx.drawing, &t.content).is_some()
            })
        });
        if changed {
            self.tell_of_file("note_drw_table_changed", file);
        }
        self.generation += 1;
    }
}
