// SPDX-License-Identifier: AGPL-3.0-or-later
//! The context menu of a dialog's selection box (X Axis / Y Axis /
//! Z Axis and XY / YZ / ZX Plane): a box that wants an axis, a direction or
//! a plane takes an absolute axis or an origin plane without an axis system
//! and without the origin arrows being shown. The front ends report the
//! choice here; the box is filled as if the element had been clicked, so
//! the journal and undo see an ordinary pick.

use crate::command::{FieldValue, SelItem};
use crate::reference::AbsoluteRef;
use crate::session::Session;

impl Session {
    /// The entries the context menu of selection box `key` offers: the
    /// absolute axes and origin planes the box takes. The box must be the
    /// active one (a right-click on a box makes it active first:
    /// [`Self::activate_slot`]); any other box offers none.
    pub fn slot_menu(&self, key: &str) -> Vec<AbsoluteRef> {
        if !self.slot_is_active(key) {
            return Vec::new();
        }
        AbsoluteRef::ALL
            .into_iter()
            .filter(|a| {
                a.item(&self.cx.doc)
                    .is_some_and(|item| self.slot_takes(&item))
            })
            .collect()
    }

    /// Makes selection box `key` of the open dialog the active one, keeping
    /// what it holds (the front end's right-click on a box). False when the
    /// dialog has no such box.
    pub fn activate_slot(&mut self, key: &str) -> bool {
        let Some(filled) = self.slot_value(key) else {
            return false;
        };
        if !self.slot_is_active(key) {
            self.set_field(
                key,
                FieldValue::Slot {
                    filled,
                    active: true,
                },
            );
        }
        true
    }

    /// Fills selection box `key` with an absolute axis or origin plane (the
    /// context menu's choice, or MCP `set_field` with `"Z Axis"`). Sets
    /// `error` when the dialog has no such box or the box does not take it.
    pub fn fill_slot(&mut self, key: &str, what: AbsoluteRef) {
        if !self.activate_slot(key) {
            self.error = Some("err_slot_unknown");
            return;
        }
        let Some(item) = what.item(&self.cx.doc).filter(|i| self.slot_takes(i)) else {
            self.error = Some("err_slot_refuses");
            return;
        };
        match item {
            SelItem::Frame(frame) => self.click_frame(frame, false),
            SelItem::Feature(id) => self.click(id, false),
            _ => {}
        }
    }

    /// What box `key` of the open dialog holds (`None` when there is no
    /// such box; `Some(None)` when it is empty).
    fn slot_value(&self, key: &str) -> Option<Option<crate::command::Pick>> {
        self.dialog()?
            .into_iter()
            .find(|f| f.key == key)
            .and_then(|f| match f.value {
                FieldValue::Slot { filled, .. } => Some(filled),
                _ => None,
            })
    }

    fn slot_is_active(&self, key: &str) -> bool {
        self.dialog().is_some_and(|rows| {
            rows.iter()
                .any(|f| f.key == key && matches!(f.value, FieldValue::Slot { active: true, .. }))
        })
    }

    /// Does the running command's active box take `item`? (The User
    /// Selection Filter does not apply to the menu.)
    fn slot_takes(&self, item: &SelItem) -> bool {
        self.active_command()
            .and_then(|c| c.request().pick)
            .is_some_and(|filter| self.cx.accepts(filter, item))
    }
}
