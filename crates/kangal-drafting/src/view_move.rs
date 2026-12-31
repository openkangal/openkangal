// SPDX-License-Identifier: AGPL-3.0-or-later
//! Views put or copied onto another sheet with what belongs to them
//! (docs/design/drawing-parts.md, "Another sheet").

use crate::drawing::{Drawing, ItemId, View};
use crate::drawing_annot::{SheetTable, TableContent};
use std::collections::BTreeMap;

/// Is table `t` about what view `id` shows and tagged in it? A bill of
/// material is not: it stays where it is.
fn is_of(t: &SheetTable, id: ItemId) -> bool {
    !matches!(t.content, TableContent::Bom { .. }) && t.content.view() == Some(id)
}

impl Drawing {
    /// View `id` and those on its sheet made from it, the first one first.
    pub fn family(&self, id: ItemId) -> Vec<ItemId> {
        let Some((sheet, _)) = self.view(id) else {
            return Vec::new();
        };
        let mut out = vec![id];
        let mut k = 0;
        while k < out.len() {
            let below = |v: &&View| v.kind.parent() == Some(out[k]) && !out.contains(&v.id);
            let more: Vec<ItemId> = sheet.views.iter().filter(below).map(|v| v.id).collect();
            out.extend(more);
            k += 1;
        }
        out
    }

    /// Puts `views`, all of one sheet, on sheet `to` at the places they have,
    /// or with `copy` copies of them; the ids they have there. Each brings
    /// its dimensions, notes and tables. One that is now on another sheet than
    /// the view it is made from is no longer kept in line with it.
    pub fn send_views(&mut self, views: &[ItemId], to: ItemId, copy: bool) -> Option<Vec<ItemId>> {
        self.sheet(to)?;
        let from = self.view(*views.first()?)?.0.id;
        let sheet = self.sheet(from)?;
        let mut taken: Vec<View> = (views.iter())
            .filter_map(|id| sheet.view(*id).cloned())
            .collect();
        let of_them = |t: &&SheetTable| views.iter().any(|id| is_of(t, *id));
        let mut tables: Vec<SheetTable> = sheet.tables.iter().filter(of_them).cloned().collect();
        if copy {
            let mut old: Vec<ItemId> = tables.iter().map(|t| t.id).collect();
            for v in &taken {
                old.push(v.id);
                old.extend(v.annotation_ids());
            }
            let new: BTreeMap<ItemId, ItemId> =
                old.into_iter().map(|id| (id, self.take_id())).collect();
            taken.iter_mut().for_each(|v| v.renumber(&new));
            tables.iter_mut().for_each(|t| t.renumber(&new));
        } else if from != to {
            let sheet = self.sheet_mut(from)?;
            sheet.views.retain(|v| !views.contains(&v.id));
            sheet
                .tables
                .retain(|t| !views.iter().any(|id| is_of(t, *id)));
        } else {
            return Some(views.to_vec());
        }
        let ids: Vec<ItemId> = taken.iter().map(|v| v.id).collect();
        for mut v in taken {
            v.name = self.free_view_name(to, &v.name);
            self.sheet_mut(to)?.views.push(v);
        }
        self.sheet_mut(to)?.tables.extend(tables);
        self.free_the_parted();
        self.active_sheet = to;
        Some(ids)
    }

    /// Views on another sheet than their parent are not in line with it.
    fn free_the_parted(&mut self) {
        let at: BTreeMap<ItemId, ItemId> = (self.sheets.iter())
            .flat_map(|s| s.views.iter().map(|v| (v.id, s.id)))
            .collect();
        for s in &mut self.sheets {
            for v in &mut s.views {
                let parent = v.kind.parent().and_then(|p| at.get(&p));
                if parent.is_some_and(|p| *p != s.id) {
                    v.look.free = true;
                }
            }
        }
    }

    /// The number of the sheet view `id` is on, when that is not `sheet`.
    pub fn elsewhere(&self, id: ItemId, sheet: ItemId) -> Option<usize> {
        let at = self.sheets.iter().position(|s| s.view(id).is_some())?;
        (self.sheets[at].id != sheet).then_some(at + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{Direction, Frame, ViewKind};
    use crate::drawing_view::model_front;

    fn view(d: &mut Drawing, kind: ViewKind, name: &str) -> ItemId {
        let id = d.take_id();
        let text = serde_json::json!({
            "id": id, "name": name, "kind": kind,
            "frame": Frame::of(&model_front(glam::DVec3::ZERO)),
            "scale": 1.0, "position": [100.0, 80.0],
        });
        let v: View = serde_json::from_value(text).unwrap();
        d.active_mut().views.push(v);
        id
    }

    #[test]
    fn a_view_goes_to_another_sheet_with_those_made_from_it() {
        let mut d = Drawing::new();
        let first = d.active_sheet;
        let front = view(&mut d, ViewKind::Front, "Front view");
        let side = ViewKind::Projection {
            parent: front,
            direction: Direction::Left,
        };
        let left = view(&mut d, side, "Left view");
        let second = d.add_sheet();
        d.active_sheet = first;
        assert_eq!(d.family(front), [front, left]);
        // The side view alone: free of its parent, and its parent is said.
        assert_eq!(d.send_views(&[left], second, false).unwrap(), [left]);
        assert_eq!((d.sheets[0].views.len(), d.sheets[1].views.len()), (1, 1));
        assert!(d.view(left).unwrap().1.look.free);
        assert_eq!(d.elsewhere(front, second), Some(1));
        assert_eq!(d.elsewhere(left, second), None);
        // A copy has ids of its own and a name of its own there.
        let copy = d.send_views(&[left], second, true).unwrap();
        assert_ne!(copy[0], left);
        assert_eq!(d.view(copy[0]).unwrap().1.name, "Left view (2)");
        assert_eq!(d.check(), Ok(()));
        assert!(d.send_views(&[front], 999, false).is_none());
    }
}
