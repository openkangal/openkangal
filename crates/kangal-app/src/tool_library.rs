// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tool library window ("press F2 for more information"): every tool's
//! entry from `kangal_core::help`, searchable, grouped as the window shows the
//! tools. F2 over a tool button opens it on that tool, F2 while a command runs
//! on that command, F2 otherwise (or Help > Tool Library) on the list.
//!
//! It is not modal and never touches the running command: Esc closes it only
//! when it has the focus (the last click was in it) or no command runs;
//! otherwise Esc still cancels the command.

use super::look::Tips;
use super::App;
use crate::icons;
use eframe::egui::{self, Key, RichText};
use kangal_core::help::{self, ToolHelp};
use kangal_core::i18n::tr;
use kangal_core::workbench::command_info;

/// Width of the list at the left of the window.
const LIST_WIDTH: f32 = 230.0;

pub(super) struct ToolLibrary {
    pub open: bool,
    /// The entry shown; `None` shows a hint to pick one.
    pub selected: Option<&'static str>,
    pub search: String,
    /// The tool button under the pointer in the last frame, and in this one.
    pub hovered: Option<&'static str>,
    hovered_now: Option<&'static str>,
    /// The last click was inside the window (then Esc closes it).
    pub focused: bool,
    /// Where the window was last frame.
    pub rect: egui::Rect,
    /// Scroll the list to the selected entry once.
    reveal: bool,
}

impl Default for ToolLibrary {
    fn default() -> Self {
        ToolLibrary {
            open: false,
            selected: None,
            search: String::new(),
            hovered: None,
            hovered_now: None,
            focused: false,
            rect: egui::Rect::NOTHING,
            reveal: false,
        }
    }
}

impl ToolLibrary {
    /// Opens the window on `id`, or on the list.
    pub fn show(&mut self, id: Option<&'static str>) {
        self.open = true;
        if id.is_some() {
            self.selected = id;
            self.search.clear();
        }
        self.reveal = true;
    }
}

impl App {
    /// The tooltip of a tool button or menu entry: its name (and shortcut)
    /// and the F2 hint; also notes the tool under the pointer for F2, and a
    /// right click on it opens the command's menu (command_menu.rs).
    pub(super) fn tool_tip(&mut self, resp: egui::Response, id: &str) -> egui::Response {
        if resp.hovered() {
            self.library.hovered_now = command_info(id).map(|c| c.id);
        }
        self.command_menu_on(&resp, id);
        let lang = self.session.lang;
        let name = self.session.command_name(id);
        let title = match self.session.shortcut_label(id) {
            Some(shortcut) => format!("{name} ({shortcut})"),
            None => name.to_owned(),
        };
        let summary = help::entry(id).map(|e| e.summary.get(lang));
        let tips = self.look.tips;
        if tips == Tips::None {
            return resp;
        }
        resp.on_hover_ui(|ui| {
            ui.label(title);
            if tips == Tips::Short {
                return;
            }
            if let Some(summary) = summary {
                ui.label(RichText::new(summary).small());
            }
            ui.label(RichText::new(tr(lang, "help_f2_hint")).small().weak());
        })
    }

    /// Notes `id` as the tool under the pointer, for F2.
    pub(super) fn note_hovered_tool(&mut self, id: &str) {
        self.library.hovered_now = command_info(id).map(|c| c.id);
    }

    /// F2 opens the library (call once per frame before the widgets).
    pub(super) fn library_keys(&mut self, ctx: &egui::Context) {
        // The tool hovered in the last frame (widgets are drawn after this).
        self.library.hovered = self.library.hovered_now.take();
        if !ctx.input(|i| i.key_pressed(Key::F2)) {
            return;
        }
        let running = self
            .session
            .active_id()
            .filter(|id| help::entry(id).is_some());
        let target = self.library.hovered.or(running);
        self.library.show(target);
    }

    /// Does Esc close the library rather than cancel the command?
    pub(super) fn library_takes_esc(&mut self) -> bool {
        if self.library.open && (self.library.focused || self.session.active_id().is_none()) {
            self.library.open = false;
            self.library.focused = false;
            return true;
        }
        false
    }

    /// The window, when it is open.
    pub(super) fn tool_library(&mut self, ctx: &egui::Context) {
        if !self.library.open {
            self.library.rect = egui::Rect::NOTHING;
            return;
        }
        let lang = self.session.lang;
        let view = self.viewport.rect();
        let mut open = true;
        let window = egui::Window::new(tr(lang, "tool_library"))
            .id(egui::Id::unique("tool_library"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([720.0, 460.0])
            .default_pos(view.left_top() + egui::vec2(40.0, 40.0))
            .constrain_to(view)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(LIST_WIDTH);
                        self.library_list(ui);
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("tool_library_entry")
                            .show(ui, |ui| self.library_entry(ui));
                    });
                });
            });
        let rect = window.map_or(egui::Rect::NOTHING, |w| w.response.rect);
        self.library.rect = rect;
        // Focus follows the last click: in the window or elsewhere.
        if let Some(pos) = ctx.input(|i| {
            i.pointer
                .any_pressed()
                .then(|| i.pointer.interact_pos())
                .flatten()
        }) {
            self.library.focused = rect.contains(pos);
        }
        // Esc while the search box has the keyboard (shortcuts are not read
        // then) closes it too.
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        if esc && self.library.focused {
            open = false;
        }
        if !open {
            self.library.open = false;
            self.library.focused = false;
        }
    }

    /// The search box and the tools by section.
    fn library_list(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        let search = egui::TextEdit::singleline(&mut self.library.search)
            .hint_text(tr(lang, "help_search"))
            .desired_width(LIST_WIDTH);
        let resp = ui.add(search);
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::SearchInput, true, tr(lang, "help_search"))
        });
        if resp.has_focus() {
            self.library.focused = true;
        }
        let query = self.library.search.clone();
        let reveal = std::mem::take(&mut self.library.reveal);
        egui::ScrollArea::vertical()
            .id_salt("tool_library_list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for section in help::sections() {
                    let ids: Vec<_> = section
                        .ids
                        .iter()
                        .copied()
                        .filter(|id| help::matches(id, &query))
                        .collect();
                    if ids.is_empty() {
                        continue;
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new(section.heading(lang)).small().strong());
                    for id in ids {
                        let selected = self.library.selected == Some(id);
                        let resp = ui.selectable_label(selected, tr(lang, id));
                        if resp.clicked() {
                            self.library.selected = Some(id);
                        }
                        self.command_menu_on(&resp, id);
                        if selected && reveal {
                            resp.scroll_to_me(Some(egui::Align::Center));
                        }
                    }
                }
            });
    }

    /// The selected entry: icon, name, the user's text, then the developers'.
    fn library_entry(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        let Some(e) = self.library.selected.and_then(help::entry) else {
            ui.label(tr(lang, "help_pick_tool"));
            return;
        };
        ui.horizontal(|ui| {
            if icons::has(e.id) {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
                let fg = ui.visuals().text_color();
                icons::paint(e.id, ui.painter(), icons::inset(rect, 30.0), fg, true);
            }
            ui.heading(tr(lang, e.id));
        });
        self.assign_button(ui, e.id);
        ui.label(e.summary.get(lang));
        entry_text(ui, e, lang, self.session.shortcut_label(e.id));
        ui.add_space(6.0);
        egui::CollapsingHeader::new(tr(lang, "help_dev"))
            .id_salt(("help_dev", e.id))
            .default_open(false)
            .show(ui, |ui| {
                for line in help::dev_lines(&e.dev) {
                    ui.label(RichText::new(line.replace('`', "")).small().monospace());
                }
            });
    }
}

/// The user's part of an entry under its headings.
fn entry_text(
    ui: &mut egui::Ui,
    e: &ToolHelp,
    lang: kangal_core::i18n::Lang,
    keys: Option<String>,
) {
    let heading = |ui: &mut egui::Ui, key: &str| {
        ui.add_space(6.0);
        ui.label(RichText::new(tr(lang, key)).strong());
    };
    if !e.when.is_empty() {
        heading(ui, "help_when");
        ui.label(e.when.get(lang));
    }
    if !e.steps.is_empty() {
        heading(ui, "help_steps");
        for (i, step) in e.steps.iter().enumerate() {
            ui.label(format!("{}. {}", i + 1, step.get(lang)));
        }
    }
    if !e.inputs.is_empty() {
        heading(ui, "help_inputs");
        for input in e.inputs {
            ui.label(format!("• {}", input.get(lang)));
        }
    }
    for (key, text) in [
        ("help_creates", e.creates),
        ("help_shortcuts", e.shortcuts),
        ("help_tips", e.tips),
    ] {
        // The shortcut the user has now, when the entry's text says another.
        let now = (key == "help_shortcuts")
            .then_some(keys.as_deref())
            .flatten()
            .filter(|k| *k != text.get(lang));
        if !text.is_empty() || now.is_some() {
            heading(ui, key);
            if !text.is_empty() {
                ui.label(text.get(lang));
            }
            if let Some(keys) = now {
                ui.label(format!("{}: {keys}", tr(lang, "sc_col_keys")));
            }
        }
    }
}
