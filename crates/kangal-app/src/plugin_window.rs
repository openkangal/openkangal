// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tools > Plugins... (docs/design/plugins.md): what is in the user's plugin
//! folder, what each plugin adds and may do, on and off.

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::i18n::{tr, Lang};
use kangal_plugin::{Loaded, Manifest};

#[derive(Default)]
pub(super) struct PluginDesk {
    open: bool,
    /// The plugin whose removal waits for a yes, by its folder.
    removing: Option<String>,
    /// Removed in this run; still loaded until the next start.
    removed: Vec<String>,
    note: String,
}

impl PluginDesk {
    /// Closed as by its cross.
    pub(super) fn close(&mut self) {
        self.open = false;
    }
}

enum Asked {
    Turn(&'static str, bool),
    Materials(&'static Loaded),
    Remove(&'static Loaded),
}

impl App {
    /// Once a frame: the window, and the stored state after a change.
    pub(super) fn plugin_work(&mut self, ctx: &egui::Context) {
        if self.session.interface_mut().take_plugin_window() {
            self.plugins.open = true;
        }
        if let Some(state) = kangal_plugin::take_change() {
            self.prefs.set(kangal_plugin::STATE_KEY, state);
        }
        if !self.plugins.open {
            return;
        }
        let lang = self.session.lang;
        let mut open = true;
        let mut asked = None;
        egui::Window::new(tr(lang, "plugin_window_title"))
            .id(egui::Id::unique("plugin_window"))
            .open(&mut open)
            .default_size([460.0, 420.0])
            .default_pos(self.viewport.rect().left_top() + egui::vec2(120.0, 60.0))
            .show(ctx, |ui| {
                ui.weak(tr(lang, "pw_safe"));
                self.site_links(ui, kangal_core::site::Place::Plugins);
                if !self.plugins.note.is_empty() {
                    ui.label(&self.plugins.note);
                }
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if kangal_plugin::all().is_empty() {
                        ui.label(tr(lang, "pw_none"));
                    }
                    for p in kangal_plugin::all() {
                        if !self.plugins.removed.contains(&p.folder) {
                            asked = one(ui, lang, p, &mut self.plugins.removing).or(asked.take());
                            ui.separator();
                        }
                    }
                });
            });
        self.plugins.open = open;
        match asked {
            Some(Asked::Turn(id, on)) => kangal_plugin::set_on(id, on),
            Some(Asked::Materials(p)) => self.plugin_materials(p),
            Some(Asked::Remove(p)) => self.remove_plugin(p),
            None => {}
        }
    }

    fn plugin_materials(&mut self, p: &Loaded) {
        let read = kangal_plugin::read_materials(&mut self.session, p);
        self.plugins.note = read.unwrap_or_else(|why| why);
    }

    fn remove_plugin(&mut self, p: &Loaded) {
        if let Some(m) = &p.manifest {
            kangal_plugin::set_on(&m.id, false);
        }
        #[cfg(not(target_arch = "wasm32"))]
        match kangal_plugin::folder::remove(std::path::Path::new(&p.place)) {
            Ok(to) => {
                let text = tr(self.session.lang, "pw_removed");
                self.plugins.note = text.replace("{}", &to.display().to_string());
                self.plugins.removed.push(p.folder.clone());
            }
            Err(e) => self.plugins.note = e,
        }
    }
}

/// One plugin of the list.
fn one(
    ui: &mut egui::Ui,
    lang: Lang,
    p: &'static Loaded,
    removing: &mut Option<String>,
) -> Option<Asked> {
    let mut asked = None;
    ui.push_id(&p.folder, |ui| {
        match &p.manifest {
            Some(m) => asked = described(ui, lang, p, m),
            None => {
                ui.label(RichText::new(&p.folder).strong());
            }
        }
        if let Some(problem) = &p.problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        ui.horizontal_wrapped(|ui| {
            let waits = removing.as_ref() == Some(&p.folder);
            if !waits {
                if ui.button(tr(lang, "pw_remove")).clicked() {
                    *removing = Some(p.folder.clone());
                }
                return;
            }
            ui.label(tr(lang, "pw_remove_sure"));
            if ui.button(tr(lang, "pw_remove_yes")).clicked() {
                asked = Some(Asked::Remove(p));
                *removing = None;
            }
            if ui.button(tr(lang, "pw_remove_no")).clicked() {
                *removing = None;
            }
        });
    });
    asked
}

fn described(
    ui: &mut egui::Ui,
    lang: Lang,
    p: &'static Loaded,
    m: &'static Manifest,
) -> Option<Asked> {
    let mut asked = None;
    let mut on = kangal_plugin::is_on(&m.id);
    let title = RichText::new(format!("{} {}", m.name, m.version)).strong();
    let check = ui.add_enabled(p.problem.is_none(), egui::Checkbox::new(&mut on, title));
    if check.changed() {
        asked = Some(Asked::Turn(&m.id, on));
    }
    if kangal_plugin::wants_again(&m.id) {
        ui.label(tr(lang, "pw_wants_more"));
    }
    if !m.about.is_empty() {
        ui.label(&m.about);
    }
    if !m.author.is_empty() {
        ui.weak(&m.author);
    }
    for c in &m.commands {
        ui.label(format!("{}: {}", tr(lang, "pw_command"), c.name));
    }
    for b in &m.blocks {
        ui.label(format!("{}: {}", tr(lang, "pw_block"), b.title));
    }
    if !m.blocks.is_empty() {
        ui.weak(tr(lang, "pw_blocks_later"));
    }
    ui.label(tr(lang, "pw_may"));
    ui.label(format!("• {}", tr(lang, "pw_may_read")));
    for may in &m.may {
        ui.label(format!("• {}", tr(lang, may.text())));
    }
    if !m.materials.is_empty() && on {
        let button = ui.button(tr(lang, "pw_materials"));
        if button.clicked() {
            asked = Some(Asked::Materials(p));
        }
    }
    asked
}
