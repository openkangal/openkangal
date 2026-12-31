// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pages Toolbars and Tabs of the Customize window
//! (docs/design/interface-customize.md): the user's own toolbars and tabs,
//! tools added to or taken off any toolbar, the standard layout, and the
//! layout as text. The rules are `kangal_core::customize`.

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::command_list::CommandFilter;
use kangal_core::i18n::tr;
use kangal_core::toolbar_custom::{is_own, FAVOURITES};

/// How many tools the search on the page Toolbars offers.
const OFFERED: usize = 8;

/// A one-line text box named `label`.
pub(super) fn text_box(ui: &mut egui::Ui, text: &mut String, label: &str) -> egui::Response {
    let edit = egui::TextEdit::singleline(text)
        .hint_text(label)
        .desired_width(180.0);
    let resp = ui.add(edit);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, label));
    resp
}

impl App {
    pub(super) fn toolbars_page(&mut self, ui: &mut egui::Ui) {
        self.layout_buttons(ui);
        ui.separator();
        ui.columns(2, |columns| {
            self.toolbar_list(&mut columns[0]);
            self.toolbar_tools(&mut columns[1]);
        });
    }

    /// The standard layout, the way back from it, export and import.
    fn layout_buttons(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr(lang, "standard_layout")).clicked() {
                self.session.run("standard_layout");
            }
            let back = egui::Button::new(tr(lang, "if_put_back"));
            let can = self.session.can_restore_layout();
            if ui.add_enabled(can, back).clicked() {
                self.session.restore_layout();
            }
            if ui.button(tr(lang, "if_copy_layout")).clicked() {
                ui.copy_text(self.session.layout_text());
                self.customize.note = Some(tr(lang, "if_layout_copied").to_owned());
            }
            text_box(ui, &mut self.customize.text, tr(lang, "if_paste_layout"));
            let import = egui::Button::new(tr(lang, "if_import_layout"));
            let any = !self.customize.text.trim().is_empty();
            if ui.add_enabled(any, import).clicked() {
                let text = std::mem::take(&mut self.customize.text);
                let note = match self.session.import_layout(&text) {
                    Ok(missing) if missing.is_empty() => tr(lang, "if_layout_read").to_owned(),
                    Ok(missing) => {
                        tr(lang, "if_layout_read_missing").replace("{}", &missing.join(", "))
                    }
                    Err(_) => tr(lang, "if_layout_refused").to_owned(),
                };
                self.customize.note = Some(note);
            }
        });
        if let Some(note) = &self.customize.note {
            ui.label(note);
        }
    }

    /// The toolbars of this workbench, the user's own first, with a box each
    /// that shows it.
    fn toolbar_list(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        ui.push_id("toolbar_list", |ui| {
            ui.horizontal(|ui| {
                text_box(ui, &mut self.customize.title, tr(lang, "if_title"));
                let add = egui::Button::new(tr(lang, "if_new_toolbar"));
                let any = !self.customize.title.trim().is_empty();
                if ui.add_enabled(any, add).clicked() {
                    let title = std::mem::take(&mut self.customize.title);
                    let everywhere = self.customize.everywhere;
                    let made = self.session.add_own_toolbar(&title, everywhere);
                    self.customize.bar = made.or(self.customize.bar);
                }
            });
            ui.checkbox(&mut self.customize.everywhere, tr(lang, "if_everywhere"));
            let bars = self.session.ribbon_entries();
            let (own, program): (Vec<_>, Vec<_>) = bars.iter().partition(|b| is_own(b.group));
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (heading, list) in [("if_own", own), ("if_program", program)] {
                    if list.is_empty() {
                        continue;
                    }
                    ui.label(RichText::new(tr(lang, heading)).strong());
                    for bar in list {
                        ui.horizontal(|ui| {
                            let title = self.session.bar_title(bar.group);
                            let mut shown = bar.shown;
                            let label = format!("{}: {title}", tr(lang, "if_shown"));
                            let tick = egui::Checkbox::without_text(&mut shown);
                            let resp = ui.add_enabled(!bar.protected, tick);
                            resp.widget_info(|| {
                                let role = egui::Role::CheckBox;
                                egui::WidgetInfo::selected(role, !bar.protected, shown, &label)
                            });
                            if resp.on_hover_text(&label).changed() {
                                self.session.set_ribbon_group(bar.group, shown);
                            }
                            let chosen = self.customize.bar == Some(bar.group);
                            if ui.selectable_label(chosen, title).clicked() {
                                self.customize.bar = Some(bar.group);
                            }
                        });
                    }
                }
            });
        });
    }

    /// The tools of the toolbar chosen in the list, and a search to add one.
    fn toolbar_tools(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        let wb = self.session.cx.workbench;
        let found = (self.customize.bar).and_then(|b| self.session.ribbon.layout().toolbar(wb, b));
        let Some(bar) = found else {
            return;
        };
        let own = self.session.custom().own(bar.name).cloned();
        ui.push_id("toolbar_tools", |ui| {
            if let Some(own) = &own {
                ui.horizontal(|ui| {
                    let mut title = self.session.bar_title(own.key);
                    let fixed = own.key == FAVOURITES;
                    let edit = egui::TextEdit::singleline(&mut title).desired_width(140.0);
                    if ui.add_enabled(!fixed, edit).changed() {
                        self.session.rename_own(own.key, &title);
                    }
                    let mut everywhere = own.workbench.is_none();
                    let tick = egui::Checkbox::new(&mut everywhere, tr(lang, "if_everywhere"));
                    if ui.add_enabled(!fixed, tick).changed() {
                        self.session.set_own_everywhere(own.key, everywhere);
                    }
                    if ui.button(tr(lang, "if_delete")).clicked() {
                        self.session.delete_own(own.key);
                        self.customize.bar = None;
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.strong(self.session.bar_title(bar.name));
                    let edited = self.session.custom().is_edited(bar.name);
                    let reset = egui::Button::new(tr(lang, "if_reset_tools"));
                    if ui.add_enabled(edited, reset).clicked() {
                        self.session.reset_toolbar_tools(bar.name);
                    }
                });
            }
            self.add_tool_row(ui, bar.name);
            ui.separator();
            // The user's own toolbar lists what this build lacks as well.
            let tools: Vec<String> = match &own {
                Some(own) => own.tools.clone(),
                None => bar.items().iter().map(|i| i.key().to_owned()).collect(),
            };
            let missing: Vec<String> = (self.session.custom().missing().into_iter())
                .map(str::to_owned)
                .collect();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for tool in &tools {
                    let name = match missing.contains(tool) {
                        true => tr(lang, "if_missing").replace("{}", tool),
                        false => self.session.command_name(tool).to_owned(),
                    };
                    ui.horizontal(|ui| {
                        self.tool_line(ui, bar.name, tool, &name, own.is_some());
                    });
                }
            });
        });
    }

    fn tool_line(&mut self, ui: &mut egui::Ui, bar: &str, tool: &str, name: &str, own: bool) {
        let lang = self.session.lang;
        let small = |ui: &mut egui::Ui, text: &str, key: &str| {
            let label = tr(lang, key).replace("{}", name);
            let resp = ui.small_button(text);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
            resp.on_hover_text(&label).clicked()
        };
        if small(ui, "x", "if_remove") {
            self.session.remove_from_toolbar(bar, tool);
        }
        if own {
            if small(ui, "^", "if_earlier") {
                self.session.move_own_tool(bar, tool, -1);
            }
            if small(ui, "v", "if_later") {
                self.session.move_own_tool(bar, tool, 1);
            }
        }
        ui.label(name);
    }

    /// A search box whose hits are buttons that put the tool on `bar`.
    fn add_tool_row(&mut self, ui: &mut egui::Ui, bar: &'static str) {
        let lang = self.session.lang;
        text_box(ui, &mut self.customize.tool, tr(lang, "if_add_tool"));
        if self.customize.tool.trim().is_empty() {
            return;
        }
        let hits = self.session.command_list(&CommandFilter {
            text: self.customize.tool.clone(),
            ..Default::default()
        });
        for hit in hits.iter().take(OFFERED) {
            let button = egui::Button::new(&hit.name).frame_when_inactive(false);
            if ui.add(button).on_hover_text(&hit.location).clicked() {
                self.session.add_to_toolbar(bar, hit.id);
            }
        }
    }

    pub(super) fn tabs_page(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        ui.horizontal(|ui| {
            text_box(ui, &mut self.customize.title, tr(lang, "if_title"));
            let add = egui::Button::new(tr(lang, "if_new_tab"));
            let any = !self.customize.title.trim().is_empty() && self.session.has_document();
            if ui.add_enabled(any, add).clicked() {
                let title = std::mem::take(&mut self.customize.title);
                self.session.add_own_tab(&title);
            }
        });
        let tabs = self.session.ribbon_tabs();
        if tabs.is_empty() {
            ui.weak(tr(lang, "if_no_tabs"));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for tab in &tabs {
                let shown = self.session.ribbon_tab() == Some(tab);
                let title = self.session.bar_title(tab);
                if ui.selectable_label(shown, title).clicked() {
                    self.session.set_ribbon_tab(tab);
                }
            }
        });
        let Some(tab) = self.session.ribbon_tab() else {
            return;
        };
        ui.separator();
        if is_own(tab) {
            ui.horizontal(|ui| {
                let mut title = self.session.bar_title(tab);
                if text_box(ui, &mut title, tr(lang, "if_title")).changed() {
                    self.session.rename_own(tab, &title);
                }
                if ui.button(tr(lang, "if_delete")).clicked() {
                    self.session.delete_own(tab);
                }
            });
        }
        ui.label(tr(lang, "if_tab_holds"));
        egui::ScrollArea::vertical().show(ui, |ui| {
            for bar in self.session.ribbon_entries() {
                let (mut inside, fixed) = self.session.bar_in_tab(tab, bar.group);
                let title = self.session.bar_title(bar.group);
                let tick = egui::Checkbox::new(&mut inside, title);
                if ui.add_enabled(!fixed, tick).changed() {
                    self.session.set_bar_in_tab(tab, bar.group, inside);
                }
            }
        });
    }
}
