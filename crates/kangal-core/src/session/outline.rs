// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which selected things have a flat outline to write as DXF
//! (docs/design/drawn-files.md), and the entry of the contextual menu.

use super::Session;
use crate::command::SelItem;
use crate::naming::SubName;

/// The command that writes it.
pub const COMMAND: &str = "outline_dxf";

impl Session {
    /// Is `item` a flat face or a sketch?
    pub fn has_outline(&self, item: &SelItem) -> bool {
        match item {
            SelItem::Sub {
                name: SubName::Face(face),
                ..
            } => self.cx.face_plane(face).is_some(),
            SelItem::Feature(id) => self.cx.doc.sketch(*id).is_some(),
            _ => false,
        }
    }

    /// Is a flat face or a sketch selected, or a sketch being drawn?
    pub fn has_outline_selected(&self) -> bool {
        self.cx.active_sketch.is_some() || self.cx.selection.iter().any(|i| self.has_outline(i))
    }

    /// The contextual menu's Outline as DXF on `item`, which is then what is
    /// selected.
    pub fn outline_of(&mut self, item: SelItem) -> bool {
        if !self.has_outline(&item) || self.active_id().is_some() {
            return false;
        }
        self.cx.selection = vec![item];
        self.run(COMMAND)
    }
}
