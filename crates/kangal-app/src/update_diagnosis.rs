// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tools > Update Diagnosis (docs/design/features.md §14): the window over
//! `Session::diagnosis_rows`. When it opens, which rows it lists and what Edit, Deactivate,
//! Isolate and Delete do are the session's; this file draws and reports events.

use super::App;
use eframe::egui::{self, Key, RichText};
use kangal_core::i18n::tr;

const NAME_WIDTH: f32 = 140.0;
/// A failed feature's row: red, as its tree row.

impl App {
    /// The window, while the session has it open.
    pub(super) fn update_diagnosis_window(&mut self, ctx: &egui::Context) {
        let Some(diagnosis) = self.session.update_diagnosis() else {
            return;
        };
        let lang = self.session.lang;
        let selected = diagnosis.rows.get(diagnosis.selected).copied();
        let rows = self.session.diagnosis_rows();
        let current = rows.iter().find(|r| Some(r.feature) == selected);
        let can_edit = current.is_some_and(|r| r.editable);
        let can_delete = current.is_some_and(|r| r.deletable);
        let can_deactivate = current.is_some_and(|r| r.deactivatable);
        let can_isolate = current.is_some_and(|r| r.isolatable);
        let stopped = !self.session.cx.build.not_updated.is_empty();

        let mut open = true;
        let mut pick = None;
        let mut edit = false;
        let mut delete = false;
        let mut deactivate = false;
        let mut isolate = false;
        let can_mend = self.session.can_mend();
        let mut mend = false;
        let mut close = false;
        let view = self.viewport.rect();
        egui::Window::new(tr(lang, "update_diagnosis_title"))
            .id(egui::Id::unique("update_diagnosis"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([520.0, 220.0])
            // Where the feature dialogs open: the right side of the view, not
            // over the specification tree.
            .pivot(egui::Align2::RIGHT_TOP)
            .default_pos(view.right_top() + egui::vec2(-super::DIALOG_RIGHT_MARGIN, 10.0))
            .constrain_to(view)
            .show(ctx, |ui| {
                ui.label(tr(lang, "ud_intro"));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [NAME_WIDTH, 18.0],
                        egui::Label::new(RichText::new(tr(lang, "ud_feature")).strong()),
                    );
                    ui.label(RichText::new(tr(lang, "ud_reason")).strong());
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for row in &rows {
                            ui.horizontal(|ui| {
                                let chosen = Some(row.feature) == selected;
                                // A warning keeps its result: yellow, as
                                // its tree row; a failure red.
                                let dark = ui.visuals().dark_mode;
                                let color = if row.warning {
                                    crate::tree_icons::warned_text(dark)
                                } else {
                                    crate::tree_icons::failed_text(dark)
                                };
                                let name = ui.add_sized(
                                    [NAME_WIDTH, 18.0],
                                    egui::Button::selectable(
                                        chosen,
                                        RichText::new(&row.name).color(color),
                                    ),
                                );
                                if name.clicked() {
                                    pick = Some(row.feature);
                                }
                                ui.add(
                                    egui::Label::new(RichText::new(&row.reason).color(color))
                                        .wrap(),
                                );
                            });
                        }
                    });
                if stopped {
                    // The update stopped there.
                    ui.add(
                        egui::Label::new(RichText::new(tr(lang, "ud_not_updated")).weak()).wrap(),
                    );
                }
                ui.separator();
                // The usual order: Edit, Deactivate, Isolate, Delete.
                ui.horizontal(|ui| {
                    edit = ui
                        .add_enabled(can_edit, egui::Button::new(tr(lang, "ud_edit")))
                        .clicked();
                    // Tree operations.
                    deactivate = ui
                        .add_enabled(can_deactivate, egui::Button::new(tr(lang, "ud_deactivate")))
                        .clicked();
                    isolate = ui
                        .add_enabled(can_isolate, egui::Button::new(tr(lang, "ud_isolate")))
                        .clicked();
                    delete = ui
                        .add_enabled(can_delete, egui::Button::new(tr(lang, "ud_delete")))
                        .clicked();
                    mend = ui
                        .add_enabled(can_mend, egui::Button::new(tr(lang, "ud_mend")))
                        .clicked();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = ui.button(tr(lang, "ud_close")).clicked();
                    });
                });
            });

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            close = true;
        }
        if let Some(feature) = pick {
            self.session.diagnosis_select(feature);
        }
        if edit {
            self.session.diagnosis_edit();
        } else if delete {
            self.session.diagnosis_delete();
        } else if deactivate {
            self.session.diagnosis_deactivate();
        } else if isolate {
            self.session.diagnosis_isolate();
        } else if mend {
            self.session.diagnosis_mend();
        } else if close || !open {
            self.session.diagnosis_close();
        }
    }
}
