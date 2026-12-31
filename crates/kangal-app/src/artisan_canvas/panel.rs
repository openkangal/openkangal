// SPDX-License-Identifier: AGPL-3.0-or-later
//! The panel the Artisan canvas is in (docs/design/artisan-core.md §16):
//! beside the 3D view with a split to drag, filling the window, or folded
//! to a strip while the 3D view fills it. In the Artisan workbench without
//! an open graph it shows the start page.

use super::*;

pub(crate) use kangal_core::interface::program_window::CanvasFill as Fill;
use kangal_core::interface::program_window::GraphCanvas;

/// The i18n keys of the name and tooltip of `fill`.
pub(super) fn fill_keys(fill: Fill) -> (&'static str, &'static str) {
    match fill {
        Fill::Split => ("aw_split", "aw_split_tip"),
        Fill::Whole => ("aw_canvas", "aw_canvas_tip"),
        Fill::Strip => ("aw_view", "aw_view_tip"),
    }
}

/// The least room left for the 3D view, and for the canvas, in a split.
const VIEW_MIN: f32 = 220.0;
const CANVAS_MIN: f32 = 360.0;
/// The width of the folded canvas.
const STRIP: f32 = 64.0;
/// The share of the window the canvas opens with, in its workbench and
/// beside another one.
const SHARE_WORKBENCH: f32 = 0.6;
const SHARE_BESIDE: f32 = 0.45;

impl ArtisanCanvas {
    /// Whether the panel shows: a graph is open, or the workbench is.
    fn is_shown(&self, session: &Session) -> bool {
        self.home.is_some() || (session.in_artisan() && session.has_document())
    }

    /// How it shares the window now: a design graph has nothing to show in a
    /// 3D view.
    fn shared(&self) -> GraphCanvas {
        let alone = self.is_design();
        let fill = if alone { Fill::Whole } else { self.fill };
        GraphCanvas { fill, alone }
    }

    fn panel(&self, ui: &egui::Ui) -> egui::Panel {
        let room = ui.available_width();
        match self.shared().fill {
            Fill::Strip => egui::Panel::right("artisan_strip")
                .resizable(false)
                .exact_size(STRIP),
            // A sliver stays for the view: it keeps its size and camera.
            Fill::Whole => egui::Panel::right("artisan_full")
                .resizable(false)
                .exact_size((room - 2.0).max(1.0)),
            Fill::Split => {
                let (id, share) = if self.in_workbench || self.home.is_none() {
                    ("artisan_workbench", SHARE_WORKBENCH)
                } else {
                    ("artisan_canvas", SHARE_BESIDE)
                };
                let most = (room - VIEW_MIN).max(CANVAS_MIN);
                egui::Panel::right(id)
                    .resizable(true)
                    .default_size((room * share).max(440.0).min(most))
                    .min_size(CANVAS_MIN)
                    .max_size(most)
            }
        }
    }

    /// Draws the panel, if there is something to show in it, and reports
    /// the edits made in it to the session.
    pub fn show(&mut self, ui: &mut egui::Ui, session: &mut Session) {
        if session.take_graph_left() || (self.in_workbench && !session.in_artisan()) {
            self.close(session);
        }
        // The graph is gone (deleted, its creation undone, another document
        // in front): the canvas closes.
        if self.home.is_some_and(|h| !h.is_there(session)) {
            self.close(session);
        }
        if let Some(home) = Home::in_front(session) {
            self.open_design(session, home);
        }
        if session.take_graph_fit() {
            self.ask_fit();
        }
        if let Some(fill) = session.interface_mut().take_canvas_order() {
            self.fill = fill;
        }
        let shown = self.is_shown(session).then(|| self.shared());
        session.interface_mut().note_graph_canvas(shown);
        if !self.is_shown(session) {
            self.hovered = false;
            return;
        }
        let panel = self.panel(ui);
        match self.home {
            Some(home) if home.is_design() => self.graph_panel(panel, ui, session, home),
            _ if self.fill == Fill::Strip => {
                panel.show(ui, |ui| self.fill_buttons(ui, session.lang, false));
            }
            Some(home) => self.graph_panel(panel, ui, session, home),
            None => {
                panel.show(ui, |ui| self.start_page(ui, session));
            }
        }
    }

    fn graph_panel(
        &mut self,
        panel: egui::Panel,
        ui: &mut egui::Ui,
        session: &mut Session,
        home: Home,
    ) {
        let Some(home::Shown {
            graph,
            feedback,
            results,
        }) = home.shown(session)
        else {
            return;
        };
        let within = self.shown_inside(graph);
        let graph = self.share(within.as_ref().unwrap_or(graph));
        self.feedback = feedback;
        self.refresh_report(session, home, &graph, &results);
        self.mark_links(session, &graph);
        if let (Home::Part(id), home::Seen::Part(results)) = (home, &results) {
            self.refresh_preview(session, id, &graph, results);
        }
        let lang = session.lang;
        let mut batches: Vec<Vec<ArtisanEdit>> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        let mut asked = header::Asked::default();
        panel.show(ui, |ui| {
            asked = self.header(ui, session, home);
            ui.separator();
            let mut edits = Vec::new();
            // Folded away until a block is selected.
            if !self.selected.is_empty() {
                egui::Panel::right("artisan_inspector")
                    .resizable(true)
                    .default_size(230.0)
                    .min_size(180.0)
                    .show(ui, |ui| {
                        inspector::show(
                            ui,
                            session,
                            home,
                            &graph,
                            &self.feedback,
                            self.report.as_ref().map(|c| &c.report),
                            &self.selected,
                            &mut self.bufs,
                            &mut edits,
                            &mut errors,
                        );
                    });
            }
            batches.extend(edits.into_iter().map(|e| vec![e]));
            self.library(ui, session, home);
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| self.canvas(ui, session, &graph, &mut batches));
        });
        if let Some(id) = home.feature().filter(|_| asked.profile) {
            self.profile = session.artisan_report_in(id, &self.inside, true).ok();
        }
        let centre = self.cam.to_graph(self.rect.center());
        session.set_graph_place([centre.x.round(), centre.y.round()]);
        session.set_graph_inside(&self.inside);
        let now = ui.input(|i| i.time);
        for e in errors {
            self.message = Some((e, now));
        }
        self.show_catalogue(ui, session, home, &graph, &mut batches);
        self.show_macro(ui, session, &graph, &mut batches);
        self.show_outside(ui, lang, &graph, &mut batches);
        self.show_settings(ui, lang, &mut batches);
        self.show_saving(ui, session, now);
        self.carry(ui, session);
        batches.extend(self.placed(session, now));
        batches.extend(self.renewed(session, &graph, now));
        batches.extend(
            home.feature()
                .and_then(|id| self.dropped_edits(session, id, now)),
        );
        self.report_edits(session, home, batches, now);
        self.show_offer(ui, session, now);
        if let Some((name, blocks)) = self.to_file.take() {
            if let Err(e) = session.save_blocks(&name, blocks) {
                self.message = Some((e, now));
            }
        }
        if asked.close {
            session.run(match home {
                Home::Diagram(_) => "ana_leave_blocks",
                _ => "artisan_leave",
            });
            self.close(session);
        }
    }
}
