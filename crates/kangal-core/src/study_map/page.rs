// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which page of an analysis is in front: the study map, or one study with
//! the 3D view and its tree.

use crate::analysis::{item, ItemId};
use crate::command::{Cx, SelItem};
use crate::session::Session;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Map,
    /// The current study.
    Study,
}

impl Cx {
    /// The study comes to the front with all its connections selected: the
    /// view shows their sides.
    pub fn show_connections(&mut self) {
        let Some(a) = self.doc.analysis() else { return };
        let on = a.connections.iter().filter(|c| c.on);
        self.selection = on.map(|c| SelItem::Feature(item(c.id))).collect();
        self.analysis.page = Page::Study;
    }
}

impl Session {
    /// Is the study map in front? It makes way for a running command that
    /// needs the 3D view, and is back when that ends.
    pub fn shows_study_map(&self) -> bool {
        let covered = self.active.as_ref().is_some_and(|c| c.needs_view());
        self.is_analysis() && self.cx.analysis.page == Page::Map && !covered
    }

    /// The map comes to the front, as it was left.
    pub fn show_study_map(&mut self) {
        self.cancel();
        self.cx.analysis.page = Page::Map;
    }

    /// Study `id` comes to the front and is worked on. False when there is
    /// none.
    pub fn open_study(&mut self, id: ItemId) -> bool {
        if !self.choose_study(id) {
            return false;
        }
        self.cx.analysis.page = Page::Study;
        true
    }

    /// Study `id` is the one the commands work on.
    pub fn choose_study(&mut self, id: ItemId) -> bool {
        let there = self
            .cx
            .doc
            .analysis()
            .is_some_and(|a| a.study(id).is_some());
        if there {
            self.cancel();
            self.cx.selection.clear();
            self.cx.analysis.current = Some(id);
            self.cx.analysis.followed = None;
        }
        there
    }

    /// The running command took something from the 3D view: the user works
    /// in the study now.
    pub(crate) fn follow_pick_into_study(&mut self) {
        if self.is_analysis() {
            self.cx.analysis.page = Page::Study;
        }
    }
}
