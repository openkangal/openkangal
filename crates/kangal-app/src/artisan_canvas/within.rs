// SPDX-License-Identifier: AGPL-3.0-or-later
//! Looking into a cluster (docs/design/artisan-core.md §19): the canvas
//! shows the blocks inside, what it reports goes to them, and a line above
//! leads back out.

use super::*;
use kangal_core::artisan::engine::Node;
use kangal_core::artisan_cluster::{inside, CLUSTER};

pub(super) fn is_cluster(n: &Node) -> bool {
    n.ty == CLUSTER
}

impl ArtisanCanvas {
    /// Shows the inside of `cluster`, a block of what is shown now.
    pub(super) fn enter(&mut self, cluster: NodeId) {
        self.inside.push(cluster);
        self.look_afresh();
    }

    /// Goes back out until `depth` clusters are left.
    fn leave_to(&mut self, depth: usize) {
        let from = self.inside.get(depth).copied();
        self.inside.truncate(depth);
        self.look_afresh();
        self.selected.extend(from);
    }

    /// Another graph is on the canvas: nothing of the last one stays.
    fn look_afresh(&mut self) {
        self.selected.clear();
        self.fit_asked = true;
        self.report = None;
        self.profile = None;
        self.boxes.clear();
        self.drag = Drag::None;
        self.finder = None;
        self.catalogue = None;
        self.outside = None;
        self.choice = None;
        self.settings.close();
        self.typing = None;
        self.bufs = Default::default();
    }

    /// The blocks inside the clusters entered; none: `graph` itself is
    /// shown. A cluster that is gone (an Undo) is left.
    pub(super) fn shown_inside(&mut self, graph: &GraphDoc) -> Option<GraphDoc> {
        if self.inside.is_empty() {
            return None;
        }
        let found = inside(graph, &self.inside);
        if found.is_none() {
            self.inside.clear();
            self.look_afresh();
        }
        found
    }

    /// The way back out: the names of the clusters, each a button.
    pub(super) fn crumbs(&mut self, ui: &mut egui::Ui, lang: Lang, graph: &GraphDoc) {
        if self.inside.is_empty() {
            return;
        }
        let mut to = None;
        if ui
            .button(tr(lang, "ak_back"))
            .on_hover_text(tr(lang, "ak_back_tip"))
            .clicked()
        {
            to = Some(self.inside.len() - 1);
        }
        for depth in 0..self.inside.len() {
            let within = inside(graph, &self.inside[..depth]);
            let name = within.and_then(|g| g.layout.names.get(&self.inside[depth]).cloned());
            let name = name.unwrap_or_else(|| tr(lang, "aw_cluster").to_owned());
            let is_last = depth + 1 == self.inside.len();
            ui.weak("\u{203a}");
            if ui.selectable_label(is_last, name).clicked() && !is_last {
                to = Some(depth + 1);
            }
        }
        if let Some(depth) = to {
            self.leave_to(depth);
        }
    }
}
