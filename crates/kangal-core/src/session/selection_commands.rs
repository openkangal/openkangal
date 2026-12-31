// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of selecting that act at once: neighbours, Select All,
//! Invert, the filters all on (docs/design/selection.md). They do not end
//! the running command.

use super::{Session, NEIGHBOURS};
use crate::command::SelItem;
use crate::selecting::SelectOp;

impl Session {
    /// Group `id` was clicked in the tree: its members are selected (or go
    /// into the waiting box). Like every click in the tree it passes the
    /// User Selection Filter by.
    pub fn click_group(&mut self, id: u32, additive: bool) {
        let items: Vec<SelItem> = self
            .cx
            .doc
            .group_members(id)
            .into_iter()
            .map(SelItem::Feature)
            .collect();
        let op = if additive {
            SelectOp::Toggle
        } else {
            SelectOp::Replace
        };
        let filter = std::mem::take(&mut self.cx.filter);
        let scope = std::mem::take(&mut self.cx.selecting.scope);
        self.select_items(items, op);
        self.cx.filter = filter;
        self.cx.selecting.scope = scope;
    }

    /// Opens the dialog of group `id` (a double-click on its row).
    pub fn edit_group(&mut self, id: u32) -> bool {
        if self.active.is_some() || self.cx.doc.state.organisation.group(id).is_none() {
            return false;
        }
        let closed = (self.cx.doc.state.organisation.group(id)).is_some_and(|g| g.closed);
        self.click_group(id, false);
        self.run(if closed { "template_block" } else { "group" })
    }

    /// How the templates group `id` was made from stand to those at hand:
    /// one with something to take over before the others. `None`: it was made
    /// by hand.
    pub fn group_standing(&self, id: u32) -> Option<crate::template::Standing> {
        let group = self.cx.doc.state.organisation.group(id)?;
        let all = group.origins.iter();
        let mut all = all.map(|o| o.standing(&self.cx.memory.templates));
        let first = all.next()?;
        Some(match first.offers() {
            true => first,
            false => all.find(|s| s.offers()).unwrap_or(first),
        })
    }

    /// The features of group `id` that cannot be made, each with why: a closed
    /// block tells them at its row.
    pub fn group_failures(&self, id: u32) -> Vec<String> {
        let told = |f: crate::doc::FeatureId| {
            let why = self.cx.build.failure(f).filter(|why| !why.is_warning())?;
            let name = &self.cx.doc.feature(f)?.name;
            Some(format!("{name}: {}", why.text(self.lang)))
        };
        let members = self.cx.doc.group_members(id);
        members.into_iter().filter_map(told).collect()
    }

    /// Ungroup: the selected features leave their groups; the features stay.
    fn ungroup(&mut self) {
        let features: Vec<_> = self.cx.selected_features().collect();
        self.cx.doc.checkpoint();
        self.cx.doc.state.organisation.leave(&features);
        self.refresh();
    }

    /// Whether selecting command `id` can run now; `None` when it is not
    /// one of them.
    pub(super) fn selection_command_enabled(&self, id: &str) -> Option<bool> {
        if NEIGHBOURS.contains(&id) {
            return Some(self.neighbours_enabled(id));
        }
        match id {
            "select_all" | "select_invert" => Some(self.active.is_none() || self.takes_trap()),
            "filter_reset" => Some(
                self.cx.filter != Default::default()
                    || self.cx.selecting.scope != Default::default(),
            ),
            "scope_body" | "scope_part" => {
                Some(!self.cx.doc.is_product() && self.cx.active_sketch.is_none())
            }
            "ungroup" => Some(
                self.active.is_none()
                    && self
                        .cx
                        .selected_features()
                        .any(|f| self.cx.doc.state.organisation.group_of(f).is_some()),
            ),
            "isolate" => Some(
                !self.cx.doc.is_drawing()
                    && !self.cx.doc.is_analysis()
                    && !self.cx.doc.is_design_loop()
                    && (self.cx.selecting.isolated.is_some()
                        || self.cx.selected_features().next().is_some()),
            ),
            "hide_others" | "show_all" | "swap_hidden" => Some(self.visibility_enabled(id)),
            "trap_above_geometry" => Some(self.cx.active_sketch.is_some()),
            _ => None,
        }
    }

    /// Carries out selecting command `id`; false when it is not one.
    pub(super) fn selection_command(&mut self, id: &str) -> bool {
        if NEIGHBOURS.contains(&id) {
            self.select_neighbours(id);
            return true;
        }
        match id {
            "ungroup" => self.ungroup(),
            "isolate" => {
                self.isolate();
            }
            "filter_reset" => {
                self.cx.filter = Default::default();
                self.cx.selecting.scope = Default::default();
            }
            "select_all" => {
                let all = self.all_selectable();
                if self.active.is_some() {
                    self.feed_box(all, SelectOp::Add);
                } else {
                    self.combine(all, SelectOp::Replace, true);
                }
            }
            "select_invert" => {
                let mut rest = self.all_selectable();
                if self.active.is_some() {
                    self.feed_box(rest, SelectOp::Toggle);
                    return true;
                }
                // A picked face stands for its feature: the rest is what
                // nothing of was selected.
                let taken: Vec<_> = self.cx.selected_features().collect();
                let selection = &self.cx.selection;
                rest.retain(|item| match item {
                    SelItem::Feature(f) => !taken.contains(f),
                    _ => !selection.contains(item),
                });
                self.combine(rest, SelectOp::Replace, true);
            }
            _ => return false,
        }
        true
    }
}
