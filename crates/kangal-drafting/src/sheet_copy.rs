// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet with all on it made again, and the order of the sheets
//! (docs/design/drawing-sheets.md, "Copies and order").

use crate::drawing::{Drawing, DrawingSheet, ItemId, View, ViewKind};
use crate::drawing_annot::{SheetTable, TableContent};
use crate::drawing_dim::Attach;
use std::collections::BTreeMap;

/// The view `kind` is made from, to change.
fn parent_mut(kind: &mut ViewKind) -> Option<&mut ItemId> {
    match kind {
        ViewKind::Front => None,
        ViewKind::Isometric { parent } => parent.as_mut(),
        ViewKind::Projection { parent, .. }
        | ViewKind::Auxiliary { parent, .. }
        | ViewKind::Section { parent, .. }
        | ViewKind::Detail { parent, .. } => Some(parent),
    }
}

/// The ids of all that is on `sheet`.
fn ids_on(sheet: &DrawingSheet) -> Vec<ItemId> {
    let mut out = vec![sheet.id];
    for v in &sheet.views {
        out.push(v.id);
        out.extend(v.annotation_ids());
    }
    out.extend(sheet.item_ids());
    out.extend(sheet.blocks.iter().map(|b| b.id));
    out
}

/// Gives `id` the one `new` has for it.
fn renewed(id: &mut ItemId, new: &BTreeMap<ItemId, ItemId>) {
    if let Some(n) = new.get(id) {
        *id = *n;
    }
}

impl View {
    /// Gives it and all it holds the ids of `new`, a copy's.
    pub(crate) fn renumber(&mut self, new: &BTreeMap<ItemId, ItemId>) {
        let renew = |id: &mut ItemId| renewed(id, new);
        renew(&mut self.id);
        if let Some(parent) = parent_mut(&mut self.kind) {
            renew(parent);
        }
        self.dimensions.iter_mut().for_each(|d| renew(&mut d.id));
        self.annotations.iter_mut().for_each(|a| renew(&mut a.id));
        for n in &mut self.gdt {
            renew(&mut n.id);
            if let Attach::Dimension(d) = &mut n.attach {
                renew(d);
            }
        }
    }
}

impl SheetTable {
    /// [`View::renumber`] of a table.
    pub(crate) fn renumber(&mut self, new: &BTreeMap<ItemId, ItemId>) {
        renewed(&mut self.id, new);
        match &mut self.content {
            TableContent::Bom { view, .. }
            | TableContent::Holes { view, .. }
            | TableContent::Points { view, .. }
            | TableContent::Bends { view, .. } => renewed(view, new),
            TableContent::Cells { .. } => {}
        }
    }
}

impl Drawing {
    /// Puts a copy of sheet `id` after it and makes it active; returns its id.
    /// Its views show the same documents; one made from a view of another
    /// sheet still is.
    pub fn copy_sheet(&mut self, id: ItemId) -> Option<ItemId> {
        let at = self.sheets.iter().position(|s| s.id == id)?;
        let mut sheet = self.sheets[at].clone();
        let new: BTreeMap<ItemId, ItemId> = ids_on(&sheet)
            .into_iter()
            .map(|old| (old, self.take_id()))
            .collect();
        let renew = |id: &mut ItemId| renewed(id, &new);
        renew(&mut sheet.id);
        sheet.views.iter_mut().for_each(|v| v.renumber(&new));
        sheet.annotations.iter_mut().for_each(|a| renew(&mut a.id));
        sheet.blocks.iter_mut().for_each(|b| renew(&mut b.id));
        sheet.tables.iter_mut().for_each(|t| t.renumber(&new));
        sheet.name = self.next_sheet_name();
        let id = sheet.id;
        self.sheets.insert(at + 1, sheet);
        self.active_sheet = id;
        Some(id)
    }

    /// Makes sheet `id` the `place`th, from 1; false: it was, or there is no
    /// such sheet.
    pub fn move_sheet(&mut self, id: ItemId, place: usize) -> bool {
        let Some(at) = self.sheets.iter().position(|s| s.id == id) else {
            return false;
        };
        let to = place.clamp(1, self.sheets.len()) - 1;
        if to == at {
            return false;
        }
        let sheet = self.sheets.remove(at);
        self.sheets.insert(to, sheet);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing_annot::{AnnotKind, Annotation};

    #[test]
    fn a_copied_sheet_has_ids_of_its_own() {
        let mut d = Drawing::new();
        let id = d.active_sheet;
        let (note, table) = (d.take_id(), d.take_id());
        let sheet = d.sheet_mut(id).unwrap();
        sheet.annotations.push(Annotation {
            id: note,
            kind: AnnotKind::Line {
                a: [0.0, 0.0],
                b: [9.0, 0.0],
            },
            at: [0.0, 0.0],
            lost: false,
            pen: None,
        });
        sheet.tables.push(SheetTable {
            id: table,
            content: TableContent::plain(vec![vec!["1".into()]], false),
            at: [30.0, 30.0],
        });
        let copy = d.copy_sheet(id).unwrap();
        assert_eq!(d.check(), Ok(()));
        assert_eq!((d.sheets[1].id, d.active_sheet), (copy, copy));
        assert_eq!(d.sheets[1].name, "Sheet.2");
        assert_ne!(d.sheets[1].tables[0].id, table);
        assert_eq!(d.sheets[1].tables[0].content, d.sheets[0].tables[0].content);
        assert_eq!(d.copy_sheet(999), None);
    }

    #[test]
    fn a_sheet_goes_to_another_place() {
        let mut d = Drawing::new();
        let first = d.active_sheet;
        let (second, third) = (d.add_sheet(), d.add_sheet());
        assert!(d.move_sheet(third, 1));
        let order: Vec<ItemId> = d.sheets.iter().map(|s| s.id).collect();
        assert_eq!(order, [third, first, second]);
        assert!(!d.move_sheet(third, 1));
        assert!(d.move_sheet(third, 99));
        assert_eq!(d.sheets[2].id, third);
    }
}
