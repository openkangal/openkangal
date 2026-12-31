// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a block's menu offers to use blocks again (docs/design/
//! artisan-core.md §19): clusters, their inside and outside, files and the
//! library.

use super::*;
use kangal_core::artisan_cluster::{ClusterEdit, Definition};
use kangal_core::artisan_layout_edits::LayoutEdit;

type Batches = Vec<Vec<ArtisanEdit>>;

fn entry(ui: &mut egui::Ui, lang: Lang, key: &str) -> bool {
    let clicked = ui.button(tr(lang, key)).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

impl ArtisanCanvas {
    /// The entries of the cluster `node`, the only block selected.
    fn cluster_menu(
        &mut self,
        ui: &mut egui::Ui,
        lang: Lang,
        d: &Definition,
        node: NodeId,
        batches: &mut Batches,
    ) {
        let edit = |change| vec![ArtisanEdit::Cluster { change }];
        if entry(ui, lang, "ak_inside") {
            self.enter(node);
        }
        if entry(ui, lang, "ak_outside") {
            self.open_outside(node);
        }
        if entry(ui, lang, "aw_open_cluster") {
            batches.push(edit(ClusterEdit::Open { node }));
        }
        if d.link.is_some() {
            if entry(ui, lang, "al_update") {
                self.to_renew = Some(node);
            }
            if entry(ui, lang, "al_unlink") {
                batches.push(edit(ClusterEdit::Unlink { node }));
            }
        }
    }

    /// The entries that make one block of several, look into it, and store it.
    pub(super) fn reuse_menu(
        &mut self,
        ui: &mut egui::Ui,
        lang: Lang,
        graph: &GraphDoc,
        node: NodeId,
        batches: &mut Batches,
    ) {
        if !self.is_design() {
            let own = graph.graph.node(node).and_then(Definition::of);
            match own.filter(|_| self.selected.len() == 1) {
                Some(d) => self.cluster_menu(ui, lang, &d, node, batches),
                None if entry(ui, lang, "aw_make_cluster") => {
                    let change = ClusterEdit::Make {
                        nodes: self.selected.iter().copied().collect(),
                        name: tr(lang, "aw_cluster").to_owned(),
                    };
                    batches.push(vec![ArtisanEdit::Cluster { change }]);
                }
                None => {}
            }
        }
        let name = || {
            let own = graph.layout.names.get(&node).cloned();
            own.unwrap_or_else(|| tr(lang, "aw_blocks").to_owned())
        };
        if !self.is_design() && entry(ui, lang, "aw_to_file") {
            self.to_file = self.selection(graph).map(|blocks| (name(), blocks));
        }
        if entry(ui, lang, "al_to_library") {
            self.to_library = self.selection(graph).map(|blocks| (name(), blocks));
        }
        if self.is_design() || !self.inside.is_empty() {
            return;
        }
        let mut shown = !graph.layout.hidden.contains(&node);
        if ui.checkbox(&mut shown, tr(lang, "aw_preview")).clicked() {
            let edit = |n: &NodeId| ArtisanEdit::Layout {
                change: LayoutEdit::Preview { node: *n, shown },
            };
            batches.push(self.selected.iter().map(edit).collect());
            ui.close();
        }
    }

    /// The edit that brings a linked cluster to what its library has now.
    pub(super) fn renewed(
        &mut self,
        session: &Session,
        graph: &GraphDoc,
        now: f64,
    ) -> Option<Vec<ArtisanEdit>> {
        let node = graph.graph.node(self.to_renew.take()?)?;
        match session.library_update(node) {
            Ok(edit) => Some(vec![edit]),
            Err(why) => {
                self.message = Some((why, now));
                None
            }
        }
    }
}
