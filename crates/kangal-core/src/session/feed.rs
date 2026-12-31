// SPDX-License-Identifier: AGPL-3.0-or-later
//! Many objects at once, into the selection or into the pick box of the
//! running command: what a trap caught, the neighbours of a pick, the
//! result of a search (docs/design/selection.md).

use super::Session;
use crate::command::{FieldValue, SelItem};
use crate::selecting::{SelectOp, TrapShape};

impl Session {
    /// `items` replace, extend or reduce the selection as `op` says; while a
    /// command's box waits for objects they go into the box instead (there
    /// `Replace` adds, as a click in a box does). What the User Selection
    /// Filter or the scope refuses is left out.
    pub fn select_items(&mut self, items: Vec<SelItem>, op: SelectOp) {
        let _rec = self.rec(|_| Some(Self::items_step(&items, op)));
        if self.active.is_some() {
            self.feed_box(items, op);
        } else {
            self.combine(items, op, true);
        }
    }

    /// The selection becomes what `op` makes of it and `items`. `filtered`:
    /// only what the 3D view may pick.
    pub(super) fn combine(&mut self, items: Vec<SelItem>, op: SelectOp, filtered: bool) {
        self.cx.committed = None;
        if op == SelectOp::Replace {
            self.cx.selection.clear();
        }
        // A trap gives no point: what it catches is placed by default.
        self.forget_points(&items);
        for item in items {
            let at = self.cx.selection.iter().position(|s| *s == item);
            match (op, at) {
                (SelectOp::Remove | SelectOp::Toggle, Some(i)) => {
                    self.cx.selection.remove(i);
                }
                (SelectOp::Remove, None) | (SelectOp::Replace | SelectOp::Add, Some(_)) => {}
                (_, None) => {
                    if !filtered || self.pickable(&item) {
                        self.cx.selection.push(item);
                    }
                }
            }
        }
    }

    /// Whether a trap drawn now goes into the box of the running command: a
    /// dialog whose active box waits for objects of the model.
    pub fn takes_trap(&self) -> bool {
        let Some(cmd) = self.active.as_ref() else {
            return false;
        };
        let request = cmd.request();
        request.dialog
            && request.pick.is_some()
            && !request.point
            && !cmd.drags_handles()
            && !self.drags_components()
            && self.active_slot().is_some()
    }

    /// Gives up the polygon trap (it was closed, or Esc was pressed): the
    /// rectangle comes back. False when no polygon was being drawn.
    pub fn end_polygon_trap(&mut self) -> bool {
        let on = self.cx.selecting.shape == TrapShape::Polygon;
        if on {
            self.cx.selecting.shape = TrapShape::Rectangle;
        }
        on
    }

    /// Whether the active box takes `item` itself, not the feature it
    /// belongs to in its place.
    pub fn takes_itself(&self, item: &SelItem) -> bool {
        self.active
            .as_ref()
            .and_then(|c| c.request().pick)
            .is_none_or(|filter| self.cx.accepts(filter, item))
    }

    /// The active selection box of the open dialog and how many objects it
    /// holds.
    fn active_slot(&self) -> Option<(&'static str, usize)> {
        let rows = self.active.as_ref()?.fields();
        rows.into_iter().find_map(|row| match row.value {
            FieldValue::Slot {
                filled,
                active: true,
            } => Some((
                row.key,
                match filled {
                    None => 0,
                    Some(crate::command::Pick::Several(n)) => n,
                    Some(_) => 1,
                },
            )),
            _ => None,
        })
    }

    /// What the active box can start neighbours from: what the command
    /// holds and the box takes.
    pub fn held_in_box(&self) -> Vec<SelItem> {
        let Some(cmd) = self.active.as_ref() else {
            return Vec::new();
        };
        let mut held = cmd.held();
        held.retain(|item| self.takes_itself(item));
        if held.is_empty() && cmd.holds_pick() {
            // The dialogs that show their objects as the selection
            // (`Command::holds_pick`). They show those of one box: while
            // another waits, the numbers differ.
            let shown = self.cx.selection.iter();
            let shown: Vec<_> = shown.filter(|i| self.takes_itself(i)).cloned().collect();
            if self.active_slot().is_some_and(|s| s.1 == shown.len()) {
                held = shown;
            }
        }
        held
    }

    /// Offers `items` to the active box one after the other, as clicks
    /// would. A box that takes one object keeps the first; the feeding ends
    /// where the dialog goes on to another box.
    pub(super) fn feed_box(&mut self, items: Vec<SelItem>, op: SelectOp) {
        let Some((key, mut count)) = self.active_slot() else {
            return;
        };
        // One preview at the end, not one after each object.
        self.catch_up();
        let later = std::mem::replace(&mut self.previews_later, true);
        let mut first: Option<SelItem> = None;
        let mut taken = 0;
        for item in items {
            if !self.pickable(&item) || !self.prefers(&item) {
                continue;
            }
            let Some(want) = self
                .active
                .as_ref()
                .and_then(|c| self.wanted(c.as_ref(), item.clone()))
            else {
                continue;
            };
            let held = |s: &Self| s.active.as_ref().is_some_and(|c| c.held().contains(&want));
            let was_held = held(self);
            match op {
                SelectOp::Replace | SelectOp::Add if was_held => continue,
                SelectOp::Remove if !was_held => continue,
                _ => {}
            }
            self.offer(want.clone(), true);
            // The rows tell the new number, though the preview still waits.
            self.catch_up();
            let Some((_, now)) = self.active_slot().filter(|s| s.0 == key) else {
                // The dialog went on, or the command finished.
                taken += 1;
                break;
            };
            if was_held {
                taken += 1;
                count = now;
                continue;
            }
            if now < count {
                // The box did not say it held the object, and gave it up:
                // it goes back in.
                self.offer(want, true);
                self.catch_up();
            } else if now == count && count > 0 {
                let reports = self.active.as_ref().is_some_and(|c| !c.held().is_empty());
                if reports && !held(self) {
                    continue; // Refused: the next one may do.
                }
                // The box holds one object, and this one took the place of
                // the last: the first caught stays.
                if let Some(first) = first.take() {
                    self.offer(first, true);
                }
                taken += 1;
                break;
            } else {
                taken += 1;
                first.get_or_insert(want);
                count = now;
            }
        }
        self.previews_later = later;
        if !later {
            self.finish_preview();
        }
        if taken > 0 {
            self.error = None;
        }
    }
}
