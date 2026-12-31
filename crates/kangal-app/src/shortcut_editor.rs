// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tools > Keyboard Shortcuts (docs/design/shortcuts.md): the window over
//! `shortcuts::ShortcutEditor`. All rules (conflicts, reserved keys, apply /
//! discard) are the session's; this file draws and reports events, the keys come
//! from shortcut_keys.rs.

use super::{shortcut_file_view, App};
use eframe::egui::{self, Key, RichText};
use kangal_core::i18n::tr;

/// Layout memory of the window.
#[derive(Default)]
pub(super) struct ShortcutUi {
    /// The search box.
    search: String,
    /// Esc ended a key capture in this frame: it must not also close the window.
    pub(super) esc_used: bool,
    /// The command the list was last scrolled to.
    shown: Option<&'static str>,
}

const NAME_WIDTH: f32 = 190.0;
const WHERE_WIDTH: f32 = 250.0;

/// A left-aligned cell of a fixed width.
fn cell<R>(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 20.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_width(width);
            add(ui)
        },
    )
    .inner
}

impl App {
    /// Esc belongs to the editor while its window is open.
    pub(super) fn shortcut_takes_esc(&self) -> bool {
        self.session.shortcut_editor().is_some()
    }

    /// The window, when the editor is open.
    pub(super) fn shortcut_window(&mut self, ctx: &egui::Context) {
        let Some(editor) = self.session.shortcut_editor() else {
            self.shortcut_ui = ShortcutUi::default();
            return;
        };
        let lang = self.session.lang;
        let selected = editor.selected;
        let capturing = editor.capturing;
        let two = editor.two;
        let first = editor.first;
        let refused = editor.refused;
        let file_note = editor.file_note;
        let loading = editor.loading.clone();
        let question = self.session.shortcut_question();
        let mut rows = self.session.shortcut_rows(&self.shortcut_ui.search);
        // A command chosen elsewhere is brought into sight.
        let reveal = selected.filter(|_| selected != self.shortcut_ui.shown);
        self.shortcut_ui.shown = selected;
        if reveal.is_some_and(|id| rows.iter().all(|r| r.id != id)) {
            self.shortcut_ui.search.clear();
            rows = self.session.shortcut_rows("");
        }
        let session = &self.session;
        let name_of = |id: &str| session.command_name(id).trim_end_matches("...").to_owned();

        let mut open = true;
        let mut ok = false;
        let mut cancel = false;
        let mut pick: Option<&'static str> = None;
        let mut assign = false;
        let mut assign_two = false;
        let mut clear = false;
        let mut reset = false;
        let mut reset_all = false;
        let mut save = false;
        let mut load = false;
        let mut take: Option<bool> = None;
        let mut answer: Option<bool> = None;
        let view = self.viewport.rect();
        egui::Window::new(tr(lang, "shortcuts_title"))
            .id(egui::Id::unique("shortcut_editor"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([680.0, 480.0])
            .default_pos(view.left_top() + egui::vec2(60.0, 40.0))
            .constrain_to(view)
            .show(ctx, |ui| {
                if let Some(loading) = &loading {
                    take = shortcut_file_view::show(ui, session, loading);
                    return;
                }
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.shortcut_ui.search)
                        .hint_text(tr(lang, "sc_search_hint"))
                        .desired_width(f32::INFINITY),
                );
                search.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::SearchInput,
                        true,
                        tr(lang, "sc_search_hint"),
                    )
                });
                ui.horizontal(|ui| {
                    for (key, width) in [
                        ("sc_col_command", NAME_WIDTH),
                        ("sc_col_where", WHERE_WIDTH),
                    ] {
                        cell(ui, width, |ui| {
                            ui.label(RichText::new(tr(lang, key)).small().strong());
                        });
                    }
                    ui.label(RichText::new(tr(lang, "sc_col_keys")).small().strong());
                });
                egui::ScrollArea::vertical()
                    .id_salt("shortcut_rows")
                    .auto_shrink([false, false])
                    .max_height((ui.available_height() - 124.0).max(120.0))
                    .show(ui, |ui| {
                        for row in &rows {
                            ui.horizontal(|ui| {
                                let on = selected == Some(row.id);
                                let resp =
                                    cell(ui, NAME_WIDTH, |ui| ui.selectable_label(on, &row.name));
                                if resp.clicked() {
                                    pick = Some(row.id);
                                }
                                if reveal == Some(row.id) {
                                    resp.scroll_to_me(Some(egui::Align::Center));
                                }
                                cell(ui, WHERE_WIDTH, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&row.location).small().weak(),
                                        )
                                        .truncate(),
                                    );
                                });
                                let keys = if row.shortcuts.is_empty() {
                                    RichText::new(tr(lang, "sc_none")).weak()
                                } else if row.changed {
                                    RichText::new(row.shortcuts.join(", ")).strong()
                                } else {
                                    RichText::new(row.shortcuts.join(", "))
                                };
                                ui.label(keys);
                            });
                        }
                    });
                ui.separator();
                // What the last key press asked.
                if let Some(question) = &question {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(question);
                        if ui.button(tr(lang, "sc_reassign")).clicked() {
                            answer = Some(true);
                        }
                        if ui.button(tr(lang, "sc_keep")).clicked() {
                            answer = Some(false);
                        }
                    });
                } else if let Some((s, why)) = refused {
                    ui.label(
                        tr(lang, "sc_refused")
                            .replacen("{}", &s.to_string(), 1)
                            .replacen("{}", tr(lang, why), 1),
                    );
                } else if let Some(key) = file_note {
                    ui.label(tr(lang, key));
                } else if let Some(first) = first {
                    ui.label(tr(lang, "sc_second_key").replacen("{}", &first.to_string(), 1));
                } else if let (true, Some(id)) = (capturing, selected) {
                    let key = if two { "sc_press_two" } else { "sc_press_key" };
                    ui.label(tr(lang, key).replacen("{}", &name_of(id), 1));
                } else if selected.is_none() {
                    ui.weak(tr(lang, "sc_pick"));
                } else {
                    ui.label("");
                }
                ui.horizontal(|ui| {
                    let some = selected.is_some();
                    assign = ui
                        .add_enabled(some, egui::Button::new(tr(lang, "sc_assign")))
                        .clicked();
                    assign_two = ui
                        .add_enabled(some, egui::Button::new(tr(lang, "sc_assign_two")))
                        .clicked();
                    clear = ui
                        .add_enabled(some, egui::Button::new(tr(lang, "sc_clear")))
                        .clicked();
                    reset = ui
                        .add_enabled(some, egui::Button::new(tr(lang, "sc_reset")))
                        .clicked();
                    reset_all = ui.button(tr(lang, "sc_reset_all")).clicked();
                    ui.separator();
                    save = ui.button(tr(lang, "sc_file_save")).clicked();
                    load = ui.button(tr(lang, "sc_file_load")).clicked();
                });
                // A line of their own: beside the others they covered the last.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    cancel = ui.button(tr(lang, "cancel")).clicked();
                    ok = ui.button(tr(lang, "ok")).clicked();
                });
            });

        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        let esc_used = std::mem::take(&mut self.shortcut_ui.esc_used);
        if esc && !esc_used && !capturing {
            match loading {
                Some(_) => take = Some(false),
                None => cancel = true,
            }
        }
        if let Some(editor) = self.session.shortcut_editor_mut() {
            if let Some(id) = pick {
                editor.select(id);
                self.shortcut_ui.shown = editor.selected;
            }
            if let Some(take) = take {
                editor.answer_loading(take);
            }
            if assign {
                editor.start_capture();
            }
            if assign_two {
                editor.start_capture_two();
            }
            if clear {
                editor.clear_selected();
            }
            if reset {
                editor.reset_selected();
            }
            if reset_all {
                editor.reset_all();
            }
            if let Some(reassign) = answer {
                editor.resolve(reassign);
            }
        }
        if save {
            self.session.save_shortcuts_file();
        }
        if load {
            self.session.load_shortcuts_file();
        }
        if ok {
            self.session.shortcut_editor_ok();
        } else if cancel || !open {
            self.session.shortcut_editor_cancel();
        }
    }
}
