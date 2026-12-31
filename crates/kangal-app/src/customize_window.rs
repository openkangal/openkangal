// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tools > Customize (docs/design/interface-customize.md): the window with a
//! page per subject. The pages Look, Tree, Documents and Mouse are drawn
//! from the table of rows (`kangal_core::interface::rows`); the other pages have
//! files of their own (customize_commands.rs, customize_toolbars.rs,
//! customize_keys.rs, customize_macros.rs). Every change applies at once: the standard is one
//! click away, so there is nothing to confirm.

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::command_list::CommandFilter;
use kangal_core::i18n::tr;
use kangal_core::interface::rows::{rows_of, Kind, Page, Row, RowValue};
use serde_json::{json, Value};

/// What is typed and chosen in the window; nothing of it is stored.
#[derive(Default)]
pub(super) struct CustomizeUi {
    pub filter: CommandFilter,
    /// Only the commands of the workbench in use.
    pub this_workbench: bool,
    /// The title being typed for a new toolbar or tab.
    pub title: String,
    pub everywhere: bool,
    /// The toolbar shown on the page Toolbars.
    pub bar: Option<&'static str>,
    /// The tool looked for to add to it.
    pub tool: String,
    pub text: String,
    /// What the last import or copy did.
    pub note: Option<String>,
}

/// Width of the names in front of the values.
const LABEL_WIDTH: f32 = 230.0;

impl App {
    /// Esc closes the window when no command runs.
    pub(super) fn customize_takes_esc(&mut self) -> bool {
        let open = self.session.interface().window().is_some();
        if open && self.session.active_id().is_none() {
            self.session.interface_mut().show_window(None);
            return true;
        }
        false
    }

    /// The window, while it is open.
    pub(super) fn customize_window(&mut self, ctx: &egui::Context) {
        let Some(page) = self.session.interface().window() else {
            return;
        };
        let lang = self.session.lang;
        let view = self.viewport.rect();
        let mut open = true;
        let mut chosen = page;
        egui::Window::new(tr(lang, "customize_title"))
            .id(egui::Id::unique("customize_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([720.0, 460.0])
            .default_pos(view.left_top() + egui::vec2(60.0, 40.0))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for p in Page::ALL {
                        ui.selectable_value(&mut chosen, p, tr(lang, p.label()));
                    }
                });
                ui.separator();
                match page {
                    Page::Commands => self.commands_page(ui),
                    Page::Toolbars => self.toolbars_page(ui),
                    Page::Tabs => self.tabs_page(ui),
                    Page::Keyboard => self.keyboard_page(ui),
                    Page::Macros => self.macros_page(ui),
                    _ => self.rows_page(ui, page),
                }
            });
        let next = open.then_some(chosen);
        // A command run from the window may have changed the page or closed it.
        if next != Some(page) && self.session.interface().window() == Some(page) {
            self.session.interface_mut().show_window(next);
            self.customize.note = None;
        }
    }

    /// A page of rows under their headings.
    fn rows_page(&mut self, ui: &mut egui::Ui, page: Page) {
        let lang = self.session.lang;
        egui::ScrollArea::vertical()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let mut group = "";
                for row in rows_of(page) {
                    if row.group != group {
                        group = row.group;
                        ui.add_space(6.0);
                        ui.label(RichText::new(tr(lang, group)).strong());
                    }
                    if let Some(value) = self.row_editor(ui, row) {
                        self.session.interface_mut().set(row.key, &value);
                    }
                    // The background is set on the page that has both.
                    if row.key == "theme" && ui.button(tr(lang, "view_background")).clicked() {
                        self.session.interface_mut().show_window(None);
                        self.session.run("view_background");
                    }
                }
                if page == Page::Mouse {
                    ui.add_space(6.0);
                    ui.label(RichText::new(tr(lang, "if_direction_note")).weak());
                }
                ui.add_space(10.0);
                if ui.button(tr(lang, "if_reset_page")).clicked() {
                    self.session.interface_mut().reset_page(page);
                }
            });
    }

    /// One row: its name and an editor of its kind. The new value when the
    /// user changed it.
    fn row_editor(&self, ui: &mut egui::Ui, row: &Row) -> Option<Value> {
        let lang = self.session.lang;
        let label = tr(lang, row.label);
        let value = self.session.interface().value(row);
        if let RowValue::Bool(mut on) = value {
            return ui.checkbox(&mut on, label).changed().then(|| json!(on));
        }
        ui.horizontal(|ui| {
            let size = egui::vec2(LABEL_WIDTH, ui.spacing().interact_size.y);
            let layout = egui::Layout::left_to_right(egui::Align::Center);
            let name = ui
                .allocate_ui_with_layout(size, layout, |ui| {
                    ui.set_min_width(LABEL_WIDTH);
                    ui.label(label)
                })
                .inner;
            match (row.kind, value) {
                (Kind::Choice(words), RowValue::Choice(now)) => {
                    let mut next = now;
                    let text = |word: &str| {
                        let found = words.iter().find(|w| w.0 == word);
                        found.map_or("", |w| tr(lang, w.1))
                    };
                    egui::ComboBox::from_id_salt(row.key)
                        .selected_text(text(now))
                        .width(260.0)
                        .show_ui(ui, |ui| {
                            for (word, key) in words {
                                ui.selectable_value(&mut next, *word, tr(lang, key));
                            }
                        })
                        .response
                        .labelled_by(name.id);
                    (next != now).then(|| json!(next))
                }
                (
                    Kind::Number {
                        min,
                        max,
                        step,
                        unit,
                        ..
                    },
                    RowValue::Number(now),
                ) => {
                    let mut next = now;
                    let editor = egui::DragValue::new(&mut next)
                        .range(min..=max)
                        .speed(step * 0.2)
                        .max_decimals(0)
                        .suffix(unit);
                    let resp = ui.add(editor).labelled_by(name.id);
                    // The size of everything changes under the pointer:
                    // only once the value is let go.
                    let done = if row.key == "scale" {
                        self.scale_done(ui, &resp, &mut next, now)
                    } else {
                        next != now
                    };
                    done.then(|| json!(next))
                }
                _ => None,
            }
        })
        .inner
    }

    /// Keeps the value of a drag that is not applied before it ends in the
    /// window's memory; true once it should be applied.
    fn scale_done(&self, ui: &egui::Ui, resp: &egui::Response, next: &mut f64, now: f64) -> bool {
        let id = resp.id.with("pending");
        if resp.dragged() || resp.has_focus() {
            if *next != now {
                ui.data_mut(|d| d.insert_temp(id, *next));
            }
            return false;
        }
        match ui.data_mut(|d| d.remove_temp::<f64>(id)) {
            Some(kept) => {
                *next = kept;
                kept != now
            }
            None => *next != now,
        }
    }
}
