// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several documents in the window (docs/design/workspace.md): the Window
//! menu, and what the window keeps per document that the session does not
//! (the camera, the collapsed tree branches). Which document is active and
//! what each one holds is the workspace's (`kangal_core::workspace`); this file
//! only draws the menu and swaps the view state when the active one changes.

use super::App;
use crate::viewport::ViewMemory;
use eframe::egui;
use kangal_core::doc::FeatureId;
use kangal_core::i18n::tr;
use kangal_core::workbench::window_menu_commands;
use kangal_core::workspace::DocumentId;
use std::collections::{HashMap, HashSet};

/// The window's state of the documents that are not shown.
#[derive(Default)]
pub struct DocumentViews {
    /// The document the view and the tree show now.
    shown: Option<DocumentId>,
    kept: HashMap<DocumentId, Kept>,
    /// How many were open in the last frame (closed_documents.rs).
    pub(super) open: usize,
}

impl DocumentViews {
    /// The document the view and the tree show now.
    pub(super) fn shown(&self) -> Option<DocumentId> {
        self.shown
    }

    /// The camera of a document that is not shown.
    pub(super) fn memory(&self, id: DocumentId) -> Option<ViewMemory> {
        self.kept.get(&id).map(|k| k.view)
    }
}

struct Kept {
    view: ViewMemory,
    collapsed: HashSet<Option<FeatureId>>,
}

impl App {
    /// The Window menu: the open documents, the active one checked; then
    /// Next / Previous Document.
    pub(super) fn window_menu(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        ui.menu_button(tr(lang, "menu_window"), |ui| {
            let docs = self.session.documents();
            if docs.is_empty() {
                ui.add_enabled(false, egui::Button::new(tr(lang, "window_none")));
            }
            for (i, d) in docs.iter().enumerate() {
                let mark = if d.modified { "*" } else { "" };
                let text = format!("{}  {}{mark}", i + 1, d.name);
                let button = egui::Button::new(text).selected(d.active);
                let resp = ui.add(button);
                let resp = match &d.location {
                    Some(location) => resp.on_hover_text(location),
                    None => resp,
                };
                if resp.clicked() {
                    self.show_other_document(d.id);
                    ui.close();
                }
            }
            ui.separator();
            for id in window_menu_commands() {
                self.command(ui, id);
            }
        });
    }

    /// When another document became active: keep the view state of the one
    /// shown so far, show the new one's (a document never shown starts
    /// with the starting view and fits). Forgets closed documents.
    pub(super) fn follow_active_document(&mut self) {
        let active = self.session.active_document();
        self.let_go_of_closed(active != self.doc_views.shown);
        if active == self.doc_views.shown {
            return;
        }
        if let Some(old) = self.doc_views.shown {
            if self.session.document(old).is_some() {
                let kept = Kept {
                    view: self.viewport.memory(),
                    collapsed: std::mem::take(&mut self.collapsed),
                };
                self.doc_views.kept.insert(old, kept);
            }
        }
        let open: HashSet<DocumentId> = self.session.documents().iter().map(|d| d.id).collect();
        self.doc_views.kept.retain(|id, _| open.contains(id));
        let kept = active.and_then(|id| self.doc_views.kept.remove(&id));
        self.collapsed = kept
            .as_ref()
            .map(|k| k.collapsed.clone())
            .unwrap_or_default();
        if kept.is_none() && active.is_some() {
            match self.remembered_branches() {
                Some(branches) => self.collapsed = branches,
                None => self.first_branches(),
            }
        }
        // What was searched for there is not searched for here.
        let interface = self.session.interface_mut();
        interface.set_tree_filter(interface.tree_filter().map(|_| String::new()));
        self.viewport.show_document(kept.map(|k| k.view));
        self.doc_views.shown = active;
    }
}
